# MyelinOS

MyelinOS is a development-stage x86-64 Linux From Scratch distribution with systemd and a Rust platform for supervised agent workloads. The [canonical architecture](docs/architecture-v0.1.md) defines its target behavior. The [repository audit](docs/audit.md) records the implementation gaps.

## Build the base

Use a dedicated x86-64 Linux builder with the LFS host tools, Python 3.11+, DocBook XML and XSL, xsltproc, git, curl, wget, sudo, flex, bison, and the Rust version in rust-toolchain.toml. jhalfs uses sudo, a temporary host build account, mounts and chroot. Keep the build workspace and the initially empty target on a native Linux filesystem. The [build profile](build/bootstrap/lfs-manifest.toml) pins the book, generator and kernel.

~~~bash
sudo mkdir -p /mnt/myelin-lfs
bash build/bootstrap/build-lfs-base.sh
~~~

The driver generates the kernel configuration and package build commands, compiles the LFS base, then installs and checks the Myelin binaries inside that root. Retain the target and build workspace together when resuming. For a completed trusted base, the overlay step can be rerun with `bash build/images/build-rootfs.sh /mnt/myelin-lfs`.

## Run the guest

The following commands require a completed root. Run the packaging commands on Linux and choose new output directories.

~~~bash
sudo bash build/images/build-vm-image.sh /mnt/myelin-lfs /var/tmp/myelin-vm
cd /var/tmp/myelin-vm
sha256sum -c SHA256SUMS
qemu-system-x86_64 -m 2048 -nographic -nic none -kernel vmlinuz \
  -drive file=root.ext4,format=raw,if=virtio,snapshot=on \
  -append 'root=/dev/vda rw rootwait console=ttyS0'
~~~

For WSL, package the same root with `sudo bash build/images/build-wsl-image.sh /mnt/myelin-lfs /mnt/d/MyelinOS-Build/wsl-image`. From PowerShell:

~~~powershell
wsl --import MyelinOS D:\MyelinOS-Build\installed D:\MyelinOS-Build\wsl-image\myelinos.tar.gz --version 2
wsl -d MyelinOS --cd / -- cat /etc/lfs-release
wsl -d MyelinOS --cd / -- myelin daemon-status --json
~~~

The VM boots the generated kernel. WSL supplies its own kernel and mounts the imported filesystem. The physical-disk installer is a planning prototype.

## Platform checks

~~~bash
cargo test --workspace --locked
cargo run -p myelin-cli -- probe --json
~~~

The installed myelind systemd unit serves read-only diagnostics through a Unix socket. Native Domain operations currently return an unsupported-capability error. The workspace also contains policy, resource, audit, recovery, runtime, verification, and release libraries at varying levels of integration. See the [file inventory](docs/audit-files.md) for the scope of each component.
