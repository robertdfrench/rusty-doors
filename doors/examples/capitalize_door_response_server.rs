/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright 2026 Robert D. French
 */
//! A Barebones server using only the illumos headers, and no additional
//! support. This helps validate that the headers are expressed correctly in
//! Rust.

use doors::illumos::door_h;
use doors::illumos::stropts_h;
use libc;
use std::cell::RefCell;
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::ptr;

thread_local! {
	static BUFFER: RefCell<String> = const { RefCell::new(String::new()) };
}

// The simplest possible smoke test is to see if we can both call and
// answer our own door invocation. Remember: door_create does not change
// control, but door_call and door_return do. So we only need one thread
// to pull this off.
extern "C" fn capitalize_string(
    _cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    _dp: *mut door_h::door_desc_t,
    _n_desc: libc::c_uint,
) {
    if argp.is_null() {
        unsafe {
            // Returning with no arguments in the event of failure is a
            // widespread pattern in the doors ecosystem. However, it is
            // important to note that there is no guarantee that any door_return
            // call will succeed.
            door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0);
        }
    }

    let arg = unsafe {
        std::slice::from_raw_parts(argp as *const u8, arg_size)
    };

    let arg = std::str::from_utf8(arg).unwrap();

    let (resp, res_size) = BUFFER.with(|refcell| {
        let mut buffer = refcell.borrow_mut();
        buffer.clear(); // it may have junk from a previous invocation

	// Unicode uppercase works per char, because sometimes uppercasing
	// something means turning it into more chars! "aß" -> "ASS", for
	// example.
        for ch in arg.chars() {
            buffer.extend(ch.to_uppercase());
        }

        // we can make the address and length of buffer outlive the refcell,
        // which is important since successful door returns do not invoke a
        // destructor!
        (
            buffer.as_mut_ptr().cast::<libc::c_char>(),
            buffer.len(),
        )
    });

    unsafe {
        door_h::door_return(
            resp,
            res_size,
            ptr::null_mut(),
            0,
        );
    }
}

fn main() {
    let door_path = Path::new("/tmp/capitalize_door_response.door");
    if door_path.exists() {
        fs::remove_file(door_path).unwrap();
    }
    let door_path_cstring = CString::new(door_path.to_str().unwrap()).unwrap();

    // Create a door for our "Capitalization Server"
    unsafe {
        // Create the (as yet unnamed) door descriptor.
        let server_door_fd =
            door_h::door_create(Some(capitalize_string), ptr::null_mut(), 0);

        // Create an empty file on the filesystem at `door_path`.
        fs::File::create(door_path).unwrap();

        // Give the door descriptor a name on the filesystem.
        stropts_h::fattach(server_door_fd, door_path_cstring.as_ptr());
    }

    std::thread::sleep(std::time::Duration::from_secs(5));
}
