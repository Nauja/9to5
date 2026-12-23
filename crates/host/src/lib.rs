//! Reusable syscall dispatch and host services for 9to5 runtimes.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

#[cfg(feature = "sck")]
pub mod compiler;
#[cfg(any(
    feature = "sck",
    feature = "png",
    feature = "net",
    feature = "packer",
    feature = "bf"
))]
pub use nineto5_sck as schedule_compiler;
pub mod return_frame;
pub mod syscall;
pub mod types;
#[cfg(feature = "source-map")]
pub mod value_format;

pub use return_frame::HostReturnFrame;
pub type HostMachine<M> = nineto5_lang::Machine<
    M,
    HostReturnFrame,
    nineto5_lang::ReturnStackVec<HostReturnFrame>,
    syscall::HostServiceError,
>;
