/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright 2026 Robert D. French
 */
//! Unsafe Declarations for the illumos Doors API
//!
//! This module merely re-exports the subset of the illumos doors api that we
//! need for this project. It makes no attempt at safety or ergonomics. Insofar
//! as possible, all of the definitions and item descriptions provided here are
//! verbatim Rust imports of the definitions provided in [door.h][2].
//!
//! If you are not already accustomed to working with doors in C, check out the
//! excellent [revolving-doors][1] tutorial.
//!
//! [1]: https://github.com/robertdfrench/revolving-door#revolving-doors
//! [2]: https://github.com/illumos/illumos-gate/blob/master/usr/src/uts/common/sys/door.h

#![allow(non_camel_case_types)]
use libc;

/// Signature for a Door Server Procedure
///
/// All "Server Procedures" (functions which respond to `door_call` requests)
/// must use this type signature. It accepts five arguments:
///
/// * `cookie` - a pointer to some (likely static) data. This is the same value
/// that was originally given to [`door_create`].
/// * `argp` - a pointer to a data region
/// * `arg_size` - the length, in bytes, of that data region
/// * `dp` - a pointer to an array of [`door_desc_t`] objects
/// * `n_desc` - the number of [`door_desc_t`] objects in that array.
///
/// See [`DOOR_CREATE(3C)`] for examples and further detail.
///
/// ## Examples
///
/// ### A Server Procedure Taking No Arguments
/// ```rust
/// use doors::illumos::door_h;
/// use std::ptr;
///
/// extern "C" fn hello_no_args(
///     _cookie: *mut libc::c_void,
///     _argp: *mut libc::c_char,
///     _arg_size: libc::size_t,
///     _dp: *mut door_h::door_desc_t,
///     _n_desc: libc::c_uint,
/// ) {
///     println!("Hello, world!");
///     unsafe { door_h::door_return(ptr::null_mut(), 0, ptr::null_mut(), 0) };
/// }
/// ```
///
///
/// [`DOOR_CREATE(3C)`]: https://illumos.org/man/3c/door_create
pub type door_server_procedure_t = unsafe extern "C" fn(
    cookie: *mut libc::c_void,
    argp: *mut libc::c_char,
    arg_size: libc::size_t,
    dp: *mut door_desc_t,
    n_desc: libc::c_uint,
);

pub type door_server_func_t = unsafe extern "C" fn(dip: *mut door_info_t);

pub type door_xcreate_server_func_t = unsafe extern "C" fn(
    dip: *mut door_info_t,
    startf: Option<unsafe extern "C" fn(*mut libc::c_void) -> *mut libc::c_void>,
    startfarg: *mut libc::c_void,
    crcookie: *mut libc::c_void,
) -> libc::c_int;

pub type door_xcreate_thrsetup_func_t =
    unsafe extern "C" fn(crcookie: *mut libc::c_void);

extern "C" {
    /// Turns a function into a file descriptor.
    ///
    /// The function in question must match the "Server Procedure" signature
    /// [door_server_procedure_t][1]. 
    ///
    /// See [`DOOR_CREATE(3C)`] for more details.
    ///
    /// [1]: type.door_server_procedure_t.html
    /// [`DOOR_CREATE(3C)`]: https://illumos.org/man/3c/door_create
    pub fn door_create(
        server_procedure: Option<door_server_procedure_t>,

        // Kernel stores this address for later use, and does not attempt to
        // modify the contents of the memory it references HOWEVER this pointer
        // is handed to server procedures which may mutate it, so it would be
        // disingenuous to mark it 'const'.
        cookie: *mut libc::c_void,
        attributes: door_attr_t,
    ) -> libc::c_int;

    /// Invoke a function in another process.
    ///
    /// Assuming `d` is a descriptor for a door which points to a function in
    /// another process, this function can use an instance of [door_arg_t] to
    /// send data to and receive data from the function described by `d`.
    ///
    /// See [`DOOR_CALL(3C)`] for more details.
    ///
    /// [`DOOR_CALL(3C)`]: https://illumos.org/man/3c/door_call
    pub fn door_call(d: libc::c_int, params: *mut door_arg_t) -> libc::c_int;

    /// The inverse of `door_call` - return data and control to the calling
    /// process.
    ///
    /// Use this at the end of `server_procedure` in lieu of the traditional
    /// `return` statement to transfer control back to the process which
    /// originally issued `door_call`. Like [`EXECVE(2)`], this function is
    /// terminal from the perspective of the calling function *when it
    /// succeeds*. When it fails, it isn't terminal. So that gets tricky.
    ///
    /// See [`DOOR_RETURN(3C)`].
    ///
    /// ## Warning
    ///
    /// Rust destructors are not called upon successful `door_return`, so it is
    /// up to you to prevent memory leaks. Further, because threads (and thus
    /// their state) are re-used between requests, it is vitally important that
    /// any code calling `door_return` is able to purge sensitive stack data in
    /// order to hamper an attacker's ability to exfiltrate the data of other
    /// users.
    ///
    /// [`DOOR_RETURN(3C)`]: https://illumos.org/man/3c/door_return
    /// [`EXECVE(2)`]: https://illumos.org/man/2/execve
    pub fn door_return(
        data_ptr: *mut libc::c_char,
        data_size: libc::size_t,
        desc_ptr: *mut door_desc_t,
        num_desc: libc::c_uint,
    ) -> libc::c_int;

    /// Return information associated with a door descriptor
    ///
    /// See [`DOOR_INFO(3C)`] for more information.
    ///
    /// [`DOOR_INFO(3C)`]: https://illumos.org/man/3c/door_info
    pub fn door_info(d: libc::c_int, info: *mut door_info_t) -> libc::c_int;

    /// Revoke access to a door.
    ///
    /// ### Example
    /// ```rust
    /// use doors::illumos::door_h;
    ///
    /// // Define an empty server procedure so we have something to play with.
    /// extern "C" fn hello(
    ///     _cookie: *mut libc::c_void,
    ///     _argp: *mut libc::c_char,
    ///     _arg_size: libc::size_t,
    ///     _dp: *mut door_h::door_desc_t,
    ///     _n_desc: libc::c_uint,
    /// ) {
    ///     todo!();
    /// }
    ///
    /// // Create a live door
    /// let d = unsafe { door_h::door_create(Some(hello), std::ptr::null_mut(), 0) };
    ///
    /// // Looking up info for a live door does not result in an error.
    /// let mut info: door_h::door_info_t = Default::default();
    /// let rc = unsafe { door_h::door_info(d, &mut info) };
    /// assert_eq!(rc, 0);
    ///
    /// // Revoke the door
    /// unsafe { door_h::door_revoke(d) };
    ///
    /// // Getting door info now causes an error
    /// let rc = unsafe { door_h::door_info(d, &mut info) };
    /// assert_eq!(rc, -1);
    /// ```
    /// See [`DOOR_REVOKE(3C)`] for more information.
    ///
    /// [`DOOR_REVOKE(3C)`]: https://illumos.org/man/3c/door_revoke
    pub fn door_revoke(d: libc::c_int) -> libc::c_int;

    pub fn door_ucred(info: *mut *mut libc::ucred_t) -> libc::c_int;

    pub fn door_cred(info: *mut door_cred_t) -> libc::c_int;

    pub fn door_bind(did: libc::c_int) -> libc::c_int;

    pub fn door_unbind() -> libc::c_int;

    pub fn door_getparam(
        d: libc::c_int,
        param: libc::c_int,
        out: *mut libc::size_t,
    ) -> libc::c_int;

    pub fn door_setparam(
        d: libc::c_int,
        param: libc::c_int,
        val: libc::size_t,
    ) -> libc::c_int;

    pub fn door_server_create(
        create_proc: Option<door_server_func_t>,
    ) -> Option<door_server_func_t>;

    pub fn door_xcreate(
        server_procedure: Option<door_server_procedure_t>,
        cookie: *mut libc::c_void,
        attributes: libc::c_uint,
        thr_create_func: Option<door_xcreate_server_func_t>,
        thr_setup_func: Option<door_xcreate_thrsetup_func_t>,
        crcookie: *mut libc::c_void,
        nthread: libc::c_int,
    ) -> libc::c_int;
}

#[repr(C)]
pub struct door_cred_t {
    pub dc_euid: libc::uid_t,
    pub dc_egid: libc::gid_t,
    pub dc_ruid: libc::uid_t,
    pub dc_rgid: libc::gid_t,
    pub dc_pid: libc::pid_t,
    pub dc_resv: [libc::c_int; 4],
}

/// Arguments for, and Return Values from, a Door invocation.
///
/// This is your daily driver, right here. `data_ptr` and `data_size` represent
/// the bytes you want to send to the server. `rbuf` and `rsize` represent a
/// space you've set aside to store bytes that come back from the server; after
/// [`DOOR_CALL(3C)`] completes, `data_ptr` and `data_size` will be updated to
/// point inside this space. `desc_ptr` and `desc_num` are for passing any file
/// / socket / door descriptors you'd like the server to be able to access.
///
/// See [`DOOR_CALL(3C)`] for more details, paying specific attention to the
/// fact that the kernel can decide to change `rbuf` and `rsize` out from under
/// you if they refer to a buffer that is too small. In that case the system
/// will map memory into your address space and update those variables to refer
/// to the location and size of that new memory. It's on you to clean that up!
///
/// [`DOOR_CALL(3C)`]: https://illumos.org/man/3c/door_call
#[derive(Debug)]
#[repr(C)]
pub struct door_arg_t {
    pub data_ptr: *mut libc::c_char,
    pub data_size: libc::size_t,
    pub desc_ptr: *mut door_desc_t,
    pub desc_num: libc::c_uint,
    pub rbuf: *mut libc::c_char,
    pub rsize: libc::size_t,
}

/// Descriptor structure for [`door_arg_t`]
///
/// For our purposes, this data structure and its constituent parts are mostly
/// opaque *except* that it holds any file / socket / door descriptors which we
/// would like to pass between processes.  Rust does not support nested type
/// declaration like C does, so we define each component separately. See
/// [doors.h][1] for the original (nested) definition of this type and
/// [revolving-doors][2] for a visual guide.
///
/// [1]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L124
/// [2]: https://github.com/robertdfrench/revolving-door/tree/master/A0_result_parameters
/// [3]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L111
#[repr(C)]
#[cfg_attr(target_arch = "x86_64", repr(packed(4)))] // 32-bit pack on amd64 [3]
pub struct door_desc_t {
    pub d_attributes: door_attr_t,
    pub d_data: door_desc_t__d_data,
}

/// Handling instructions for [`door_desc_t`]
///
/// Specified in the "Description" section of [`DOOR_CREATE(3C)`]. The file
/// descriptor encapsulated in a [`door_desc_t`] will need to be marked as a
/// [`DOOR_DESCRIPTOR`]. If the calling process should release this descriptor
/// to the receiving process, rather than *duplicating* it for the receiving
/// process, then it will also need to be marked with [`DOOR_RELEASE`].
///
/// [`DOOR_CREATE(3C)`]: https://illumos.org/man/3c/door_create#DESCRIPTION
pub type door_attr_t = libc::c_uint;

/// Declare that a [`door_desc_t`] contains a file descriptor.
///
/// Specified in the "Description" section of [`DOOR_CREATE(3C)`], this flag
/// tells the illumos kernel that the associated [`door_desc_t`] object contains
/// a file descriptor. All [`door_desc_t`] objects must be marked with this
/// attribute,
///
/// [`DOOR_CREATE(3C)`]: https://illumos.org/man/3c/door_create#DESCRIPTION
pub const DOOR_DESCRIPTOR: door_attr_t = 0x10000; // A file descriptor is being passed.

/// Instruct the kernel to close the descriptor after passing it to the server.
///
/// By default, file descriptors are *duplicated* into the receiving process.
/// But if we want the receiving process to take exclusive ownership of the
/// descriptor, then we need to release it here.
pub const DOOR_RELEASE: door_attr_t = 0x40000; // Passed references are also released.

/// Deliver an unref notification with door
pub const DOOR_UNREF: door_attr_t = 0x01;

/// Use a private pool of server threads
pub const DOOR_PRIVATE: door_attr_t = 0x02;

/// Deliver unref notification more than once
pub const DOOR_UNREF_MULTI: door_attr_t = 0x10;

/// Prohibit clients from sending file / socket / door descriptors
pub const DOOR_REFUSE_DESC: door_attr_t = 0x40;

/// No server thread cancel on client abort
pub const DOOR_NO_CANCEL: door_attr_t = 0x80;

/// No thread create callbacks on depletion
pub const DOOR_NO_DEPLETION_CB: door_attr_t = 0x100;

/// Descriptor is local to current process
pub const DOOR_LOCAL: door_attr_t = 0x04;

/// Door has been revoked
pub const DOOR_REVOKED: door_attr_t = 0x08;

/// Door is currently unreferenced
pub const DOOR_IS_UNREF: door_attr_t = 0x20;

/// Door has a private thread creation func
pub const DOOR_PRIVCREATE: door_attr_t = 0x200;

/// Indicates that a depletion callback is happening
pub const DOOR_DEPLETION_CB: door_attr_t = 0x400;

pub const DOOR_KERNEL_ONLY: door_attr_t = 0x800;

pub const DOOR_INVAL: libc::c_int = -1;
pub const DOOR_UNREF_DATA: *mut libc::c_void = 1 as *mut libc::c_void;
pub const DOOR_QUERY: libc::c_int = -2;

pub const DOOR_CREATE_MASK: door_attr_t = DOOR_UNREF
    | DOOR_PRIVATE
    | DOOR_UNREF_MULTI
    | DOOR_REFUSE_DESC
    | DOOR_NO_CANCEL
    | DOOR_NO_DEPLETION_CB
    | DOOR_PRIVCREATE
    | DOOR_KERNEL_ONLY;
pub const DOOR_KI_CREATE_MASK: door_attr_t = DOOR_UNREF | DOOR_UNREF_MULTI;
pub const DOOR_ATTR_MASK: door_attr_t =
    DOOR_CREATE_MASK | DOOR_LOCAL | DOOR_REVOKED | DOOR_IS_UNREF;

pub const DOOR_DELAY: door_attr_t = 0x80000;
pub const DOOR_UNREF_ACTIVE: door_attr_t = 0x100000;

pub const DOOR_PARAM_DESC_MAX: libc::c_int = 1;
pub const DOOR_PARAM_DATA_MAX: libc::c_int = 2;
pub const DOOR_PARAM_DATA_MIN: libc::c_int = 3;

pub const DOOR_CREATE: libc::c_int = 0;
pub const DOOR_REVOKE: libc::c_int = 1;
pub const DOOR_INFO: libc::c_int = 2;
pub const DOOR_CALL: libc::c_int = 3;
pub const DOOR_BIND: libc::c_int = 6;
pub const DOOR_UNBIND: libc::c_int = 7;
pub const DOOR_UNREFSYS: libc::c_int = 8;
pub const DOOR_UCRED: libc::c_int = 9;
pub const DOOR_RETURN: libc::c_int = 10;
pub const DOOR_GETPARAM: libc::c_int = 11;
pub const DOOR_SETPARAM: libc::c_int = 12;

/// `d_data` component of [`door_desc_t`]
///
/// This is not a real doors data structure *per se*, but rather the `d_data`
/// component of the [`door_desc_t`] type. It is defined in [doors.h][1]. C
/// allows for nested type definitions, while Rust does not, so we have to
/// define each component as a separate entity.
///
/// [1]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L124
/// [2]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L111
#[repr(C)]
#[cfg_attr(target_arch = "x86_64", repr(packed(4)))] // 32-bit pack on amd64 [2]
pub union door_desc_t__d_data {
    pub d_desc: door_desc_t__d_data__d_desc,
    pub d_resv: [libc::c_int; 5], /* Reserved by illumos for some reason */
}

/// `d_desc` component of [`door_desc_t`]
///
/// This is the `d_desc` component of the [`door_desc_t__d_data`] union of the
/// [`door_desc_t`] structure. See its original definition in [doors.h][1]. This
/// type is never created on its own, only in conjunction with creating a new
/// instance of [`door_desc_t`].
///
/// [1]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L124
/// [2]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L111
#[derive(Debug, Copy, Clone)]
#[repr(C)]
#[cfg_attr(target_arch = "x86_64", repr(packed(4)))] // 32-bit pack on amd64 [2]
pub struct door_desc_t__d_data__d_desc {
    pub d_descriptor: libc::c_int,
    pub d_id: door_id_t,
}

/// Opaque Door ID
pub type door_id_t = libc::c_ulonglong;

/// Door Pointer Type
///
/// Used for cookies and door identifiers.
pub type door_ptr_t = libc::c_ulonglong;

/// Structure used to return metadata from [`door_info`].
///
/// This struct is useful, primarily, for checking whether a door descriptor is
/// still valid, as in the following example:
///
/// ```rust
/// use doors::illumos::door_h;
///
/// // Define an empty server procedure so we have something to play with.
/// extern "C" fn hello(
///     _cookie: *mut libc::c_void,
///     _argp: *mut libc::c_char,
///     _arg_size: libc::size_t,
///     _dp: *mut door_h::door_desc_t,
///     _n_desc: libc::c_uint,
/// ) {
///     todo!();
/// }
///
/// // Create a live door
/// let d = unsafe { door_h::door_create(Some(hello), std::ptr::null_mut(), 0) };
///
/// // Looking up info for a live door does not result in an error.
/// let mut info: door_h::door_info_t = Default::default();
/// let rc = unsafe { door_h::door_info(d, &mut info) };
/// assert_eq!(rc, 0);
///
/// // A live door returns an info struct with valid fields
/// let pid = info.di_target;
/// assert_ne!(pid, 0);
///
/// // Destroy the door
/// unsafe { door_h::door_revoke(d) };
///
/// // Getting door info now causes an error
/// let rc = unsafe { door_h::door_info(d, &mut info) };
/// assert_eq!(rc, -1);
/// ```
/// [1]: https://github.com/illumos/illumos-gate/blob/e9ca1bbb26cad8329c3ee8858b7c5482600f15e8/usr/src/uts/common/sys/door.h#L111
#[derive(Default, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[cfg_attr(target_arch = "x86_64", repr(packed(4)))] // 32-bit pack on amd64 [1]
pub struct door_info_t {
    /// *Server process* - This is the process id (pid) of the door server for
    /// this door. If you were handed this descriptor by another process, then
    /// that process did not create the original door.
    pub di_target: libc::pid_t,

    /// *Server procedure* - This is the address of your server procedure
    /// function, relative to the door server's address space. Anyone with
    /// access to the door descriptor can view this information.
    pub di_proc: door_ptr_t,

    /// *Data cookie* - This is the value of the cookie parameter that was
    /// originally given to [`door_create`]. It looks like it may have been
    /// intended to be used as a pointer at one point, but there are not many
    /// applications in the illumos source tree which use it that way. Most
    /// applications seem to load it with application-specific flags, or just
    /// ignore it. Anyone with read access to this door on the filesystem, or
    /// anyone who obtains access to a descriptor for this door by other means,
    /// will be able to read the contents of the cookie. So don't use it for
    /// secrets!
    pub di_data: door_ptr_t,

    /// *Attributes associated with door* - This is a linear combination of the
    /// flags discussed in [`DOOR_INFO(3C)`]. Some of them can be set in the
    /// call to [`door_create`], and some of them are set for you by the
    /// operating system when you call [`door_info`].
    ///
    /// [`DOOR_INFO(3C)`]: https://illumos.org/man/3C/door_info
    pub di_attributes: door_attr_t,

    /// *Unique number* - Two doors created with the same server procedure,
    /// cookie, and attributes should still have distinct values for this field.
    pub di_uniquifier: door_id_t,

    /// 16 bytes are reserved in memory of Dennis Ritchie.
    pub di_resv: [libc::c_int; 4],
}
