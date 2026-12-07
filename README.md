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

The VM boots the generated kernel. WSL supplies its own kernel and mounts the imported filesystem.

## Build the installer ISO

The ISO targets x86-64 systems booted in UEFI mode with Secure Boot disabled. It boots into a minimal live session that runs only the GTK4 installer (a kiosk compositor, no desktop shell): choose the disk, confirm it by typing its device path, create the account and configure the desktop, then install. The installer partitions the disk, copies the LFS system, creates the user account and installs the EFI bootloader in one flow. Press Shift+F10 in the live session for a debug terminal.

The live environment needs `cage`, `foot`, GTK 4, PyGObject and Mesa on the build host (for example `cage`, `foot`, `foot-terminfo`, `python3-gi`, `gir1.2-gtk-4.0`, `adwaita-icon-theme` and `libgl1-mesa-dri` on Ubuntu). The build fails with a clear message if one of them is missing.

Build on a dedicated x86-64 Linux machine or VM. On Ubuntu or Debian, install the ISO tools `busybox-static`, `binutils`, `cpio`, `dosfstools`, `e2fsprogs`, `grub-common`, `grub-efi-amd64-bin`, `mtools`, `util-linux`, `xorriso`, and `zstd` alongside the LFS build prerequisites. The ISO copies only the installer tools and their libraries into RAM. It streams the compressed desktop filesystem from the boot medium.

The source-build command requires a trusted BLFS desktop provisioner. The pipeline invokes it as root with the absolute path to the offline LFS root. It must install GNOME, a working display manager and session, GTK 4, and the Python `gi` bindings into that root. It must enable the display manager and release any temporary mounts before returning.

The ISO builds the pinned Linux 7.3.7 kernel separately from the LFS book's kernel and userspace headers. The installer and installed system use the same kernel. The ISO profile builds storage, console, VirtualBox VMSVGA, virtio, and Myelin runtime support into the image. The build caches its output under `~/.cache/myelin-iso-kernel` and defaults to four compile jobs. Set `MYELIN_KERNEL_JOBS` on the Linux builder to change that.

~~~bash
# Linux
python3 build/bootstrap/build-iso.py --root /mnt/myelin-lfs --output /var/tmp/myelin-iso \
  --desktop-provisioner /absolute/path/to/provision-gnome.sh

# macOS or any host using a dedicated Linux builder over SSH
python3 build/bootstrap/build-iso.py --ssh builder --repo /home/builder/myelinos \
  --root /mnt/myelin-lfs --output /var/tmp/myelin-iso \
  --desktop-provisioner /absolute/path/to/provision-gnome.sh
~~~

~~~powershell
# Windows
python build/bootstrap/build-iso.py --wsl MyelinBuilder --root /mnt/myelin-lfs `
  --output /var/tmp/myelin-iso --desktop-provisioner /absolute/path/to/provision-gnome.sh
~~~

Use `--package-only` in place of `--desktop-provisioner` to package a completed desktop-enabled root. Paths and output are on the Linux builder. The output contains `myelinos.iso` and `SHA256SUMS`. To try the installation, attach the ISO and an empty virtual disk to a UEFI VM.

## Platform checks

~~~bash
cargo test --workspace --locked
cargo run -p myelin-cli -- probe --json
~~~

The installed myelind systemd unit serves read-only diagnostics through a Unix socket. Native Domain operations currently return an unsupported-capability error. The workspace also contains policy, resource, audit, recovery, runtime, verification, and release libraries at varying levels of integration. See the [file inventory](docs/audit-files.md) for the scope of each component.
