//! Linux OS-backed peer credential extraction via `SO_PEERCRED` and `pidfd_open` (§8.4, INV-03).

use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;

use myelin_identity::PeerCredentials;
use myelin_types::{ErrorClass, MyelinError, MyelinResult};

/// Extract OS-backed `PeerCredentials` from a connected `UnixStream` and verify
/// live process identity via `pidfd_open` (§8.4, INV-03).
pub fn extract_live_peer_credentials(stream: &UnixStream) -> MyelinResult<PeerCredentials> {
    let fd = stream.as_raw_fd();
    let mut ucred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;

    // SAFETY: `fd` is a valid open UnixStream socket and `ucred`/`len` are properly aligned.
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut ucred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if rc != 0 || ucred.pid <= 0 {
        return Err(MyelinError::new(
            ErrorClass::Unauthenticated,
            "failed to read SO_PEERCRED from local IPC socket",
        ));
    }

    // Verify liveness with `pidfd_open(pid, 0)` (Linux >= 5.3).
    // SAFETY: `SYS_pidfd_open` takes `(pid_t pid, unsigned int flags)` and returns a new fd or -1.
    let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, ucred.pid, 0 as libc::c_uint) };
    let live_pidfd_verified = if pidfd >= 0 {
        // SAFETY: close the pidfd immediately after confirming the live process handle.
        unsafe { libc::close(pidfd as libc::c_int) };
        true
    } else {
        false
    };

    Ok(PeerCredentials {
        uid: ucred.uid,
        gid: ucred.gid,
        pid: ucred.pid as u32,
        live_pidfd_verified,
        peer_alive: live_pidfd_verified,
    })
}
