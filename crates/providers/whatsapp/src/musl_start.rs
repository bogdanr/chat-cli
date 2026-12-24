//! Starts the Go runtime on musl.
//!
//! A Go c-archive registers its startup function as a constructor and expects
//! `(argc, argv, envp)`, which glibc passes and musl does not. Go then reads
//! its arguments through a garbage pointer and crashes as soon as the app is
//! up (<https://github.com/golang/go/issues/13492>).
//!
//! `build.rs` therefore moves that constructor to the `go_init_array` section,
//! where musl does not run it, and this constructor calls it with the
//! arguments it needs.

use std::ffi::{c_char, c_int};

type Strings = *const *const c_char;
type GoInit = unsafe extern "C" fn(c_int, Strings, Strings);

unsafe extern "C" {
    /// Set by musl before it runs constructors.
    static __environ: Strings;
    /// The bounds of the section, which the linker provides.
    static __start_go_init_array: [GoInit; 0];
    static __stop_go_init_array: [GoInit; 0];
}

#[used]
#[unsafe(link_section = ".init_array")]
static START_GO: unsafe extern "C" fn() = start_go;

unsafe extern "C" fn start_go() {
    // SAFETY: the kernel lays out the stack as argc, argv, a null, envp. No
    // code has run yet that could have replaced the environment, so walking
    // back from it reaches argc: the one slot that equals the number of
    // arguments passed on the way, since pointers are never that small.
    unsafe {
        let envp = __environ;
        let mut argc = 0;
        let mut argv = envp.sub(1);
        while argv.sub(1).cast::<usize>().read() != argc {
            argv = argv.sub(1);
            argc += 1;
        }

        let mut init = (&raw const __start_go_init_array).cast::<GoInit>();
        let end = (&raw const __stop_go_init_array).cast::<GoInit>();
        while init < end {
            (*init)(argc as c_int, argv, envp);
            init = init.add(1);
        }
    }
}
