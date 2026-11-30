"""Expand the pinned generator's Kconfig defaults into its shell configuration."""
from pathlib import Path
import sys

from kconfiglib import Kconfig

root, work, kernel_version = sys.argv[1:]
config = Kconfig("Config.in")
settings = {
    "BOOK_LFS_SYSD": "y", "WORKING_COPY": "y", "BOOK": f"{work}/book",
    "BUILDDIR": root, "GETPKG": "y", "SRC_ARCHIVE": f"{work}/sources",
    "HAVE_FSTAB": "y", "FSTAB": f"{work}/fstab", "CONFIG_BUILD_KERNEL": "y",
    "CONFIG": f"{work}/linux-{kernel_version}/.config", "HOSTNAME": "myelinos",
    "ALL_CORES": "n", "N_PARALLEL": "4", "NO_PROGRESS_BAR": "y",
    "INSTALL_LOG": "y", "LANG": "en_US.UTF-8",
}
for name, value in settings.items():
    config.syms[name].set_value(value)
for name, value in settings.items():
    if config.syms[name].str_value != value:
        sys.exit(f"Inactive jhalfs option {name}")
config.write_config(str(Path("configuration")))
