#include <assert.h>
#include <door.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stropts.h>
#include <unistd.h>

#define TYPE_AS(name, type) do { \
    printf("size/" name "=%zu\n", sizeof (type)); \
    printf("align/" name "=%zu\n", _Alignof(type)); \
} while (0)
#define TYPE(type) TYPE_AS(#type, type)
#define FIELD(type, field) \
    printf("offset/" #type "/" #field "=%zu\n", offsetof(type, field))
#define VALUE(name) printf("constant/" #name "=%lld\n", (long long)(name))

static void
abi(void)
{
    TYPE(door_arg_t);
    TYPE(door_desc_t);
    TYPE(door_info_t);
    TYPE(door_cred_t);
    TYPE(door_attr_t);
    TYPE(door_id_t);
    TYPE(door_ptr_t);
    TYPE_AS("door_desc_t__d_data",
        __typeof__(((door_desc_t *)0)->d_data));
    TYPE_AS("door_desc_t__d_data__d_desc",
        __typeof__(((door_desc_t *)0)->d_data.d_desc));
    TYPE_AS("door_server_procedure_t", door_server_procedure_t *);
    TYPE_AS("door_server_func_t", door_server_func_t *);
    TYPE_AS("door_xcreate_server_func_t", door_xcreate_server_func_t *);
    TYPE_AS("door_xcreate_thrsetup_func_t", door_xcreate_thrsetup_func_t *);
    FIELD(door_arg_t, data_ptr);
    FIELD(door_arg_t, data_size);
    FIELD(door_arg_t, desc_ptr);
    FIELD(door_arg_t, desc_num);
    FIELD(door_arg_t, rbuf);
    FIELD(door_arg_t, rsize);
    FIELD(door_desc_t, d_attributes);
    FIELD(door_desc_t, d_data);
    FIELD(door_desc_t, d_data.d_desc.d_descriptor);
    FIELD(door_desc_t, d_data.d_desc.d_id);
    FIELD(door_desc_t, d_data.d_resv);
    FIELD(door_info_t, di_target);
    FIELD(door_info_t, di_proc);
    FIELD(door_info_t, di_data);
    FIELD(door_info_t, di_attributes);
    FIELD(door_info_t, di_uniquifier);
    FIELD(door_info_t, di_resv);
    FIELD(door_cred_t, dc_euid);
    FIELD(door_cred_t, dc_egid);
    FIELD(door_cred_t, dc_ruid);
    FIELD(door_cred_t, dc_rgid);
    FIELD(door_cred_t, dc_pid);
    FIELD(door_cred_t, dc_resv);
    VALUE(DOOR_DESCRIPTOR);
    VALUE(DOOR_RELEASE);
    VALUE(DOOR_UNREF);
    VALUE(DOOR_PRIVATE);
    VALUE(DOOR_UNREF_MULTI);
    VALUE(DOOR_REFUSE_DESC);
    VALUE(DOOR_NO_CANCEL);
    VALUE(DOOR_NO_DEPLETION_CB);
    VALUE(DOOR_LOCAL);
    VALUE(DOOR_REVOKED);
    VALUE(DOOR_IS_UNREF);
    VALUE(DOOR_PRIVCREATE);
    VALUE(DOOR_DEPLETION_CB);
    VALUE(DOOR_INVAL);
    VALUE(DOOR_QUERY);
    VALUE(DOOR_CREATE_MASK);
    VALUE(DOOR_KI_CREATE_MASK);
    VALUE(DOOR_ATTR_MASK);
    VALUE(DOOR_DELAY);
    VALUE(DOOR_UNREF_ACTIVE);
    VALUE(DOOR_PARAM_DESC_MAX);
    VALUE(DOOR_PARAM_DATA_MAX);
    VALUE(DOOR_PARAM_DATA_MIN);
    VALUE(DOOR_CREATE);
    VALUE(DOOR_REVOKE);
    VALUE(DOOR_INFO);
    VALUE(DOOR_CALL);
    VALUE(DOOR_BIND);
    VALUE(DOOR_UNBIND);
    VALUE(DOOR_UNREFSYS);
    VALUE(DOOR_UCRED);
    VALUE(DOOR_RETURN);
    VALUE(DOOR_GETPARAM);
    VALUE(DOOR_SETPARAM);
    printf("constant/DOOR_UNREF_DATA=%llu\n",
        (unsigned long long)(uintptr_t)DOOR_UNREF_DATA);
}

static void
serve(void *cookie, char *argp, size_t arg_size, door_desc_t *dp,
    uint_t n_desc)
{
    assert(cookie == (void *)(uintptr_t)0x1234);
    assert(n_desc == 0);
    (void)dp;
    (void)door_return(argp, arg_size, NULL, 0);
    abort();
}

static void
server(const char *path)
{
    int fd = door_create(serve, (void *)(uintptr_t)0x1234, DOOR_NO_CANCEL);
    assert(fd >= 0);
    int file = open(path, O_CREAT | O_EXCL | O_RDWR, 0600);
    assert(file >= 0);
    assert(close(file) == 0);
    assert(fattach(fd, path) == 0);
    puts("READY");
    assert(fflush(stdout) == 0);
    assert(getchar() == 's');
    assert(fdetach(path) == 0);
    assert(door_revoke(fd) == 0);
}

static void
client(const char *path)
{
    static char data[] = {0, 1, (char)255, 'd', 'o', 'o', 'r', 0};
    char buffer[1024];
    int fd = open(path, O_RDWR);
    assert(fd >= 0);
    door_info_t info;
    assert(door_info(fd, &info) == 0);
    assert(info.di_target != getpid());
    assert((info.di_attributes & DOOR_LOCAL) == 0);
    door_arg_t arg = {0};
    arg.data_ptr = data;
    arg.data_size = sizeof (data);
    arg.rbuf = buffer;
    arg.rsize = sizeof (buffer);
    assert(door_call(fd, &arg) == 0);
    assert(arg.data_size == sizeof (data));
    assert(memcmp(arg.data_ptr, data, sizeof (data)) == 0);
    assert(arg.desc_num == 0);
    assert(arg.rbuf == buffer);
    assert(close(fd) == 0);
}

int
main(int argc, char **argv)
{
    if (argc == 2 && strcmp(argv[1], "abi") == 0) {
        abi();
        return (0);
    }
    assert(argc == 4);
    char path[4096];
    int size = snprintf(path, sizeof (path), "%s/%s.door", argv[2], argv[3]);
    assert(size > 0 && (size_t)size < sizeof (path));
    if (strcmp(argv[1], "server") == 0)
        server(path);
    else {
        assert(strcmp(argv[1], "client") == 0);
        client(path);
    }
    return (0);
}
