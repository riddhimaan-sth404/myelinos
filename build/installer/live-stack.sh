# Shared helper for the MyelinOS ISO build scripts.
#
# populate_live_session_stack assembles the minimal graphical stack for the
# live installer (kiosk compositor, terminal, GTK4/PyGObject, fonts, icons)
# into the installer initramfs. Like busybox, tar and zstd, the stack is taken
# from the build host, which must provide cage, foot, python3-gi and GTK 4.
#
# The caller must have sourced this file from bash and created $initrd.

live_die() {
    printf 'Live installer stack: %s\n' "$*" >&2
    exit 1
}

declare -A live_seen=()
live_queue=()
live_initrd=

live_enqueue_binary() { # absolute host path
    local path=$1
    [[ -x $path ]] || live_die "missing $path on the build host."
    install -Dm755 "$(readlink -f "$path")" "$live_initrd$path"
    live_queue+=("$path")
}

live_enqueue_tree_libs() { # directory inside the initramfs
    local dir=$1 file
    while IFS= read -r file; do
        live_queue+=("${file#"$live_initrd"}")
    done < <(find "$live_initrd$dir" -type f -name '*.so*' 2>/dev/null)
}

live_drain_dependencies() {
    local index=0 elf dep base
    while ((index < ${#live_queue[@]})); do
        elf=${live_queue[$index]}
        index=$((index + 1))
        while IFS= read -r dep; do
            case "$dep" in
                */ld-linux*|*/ld64.so*) continue ;;
            esac
            base=${dep##*/}
            [[ -n ${live_seen[$base]:-} ]] && continue
            live_seen[$base]=1
            install -Dm755 "$(readlink -f "$dep")" "$live_initrd$dep"
            live_queue+=("$dep")
        done < <(LC_ALL=C ldd "$elf" 2>/dev/null |
            awk '{ for (i = 1; i <= NF; i++) if ($i ~ /^\//) { print $i; break } }')
    done
}

live_tree() { # source directory, destination directory inside the initramfs
    local src=$1 dst=$2
    [[ -d $src ]] || live_die "missing $src on the build host."
    mkdir -p "$live_initrd$dst"
    cp -a "$src/." "$live_initrd$dst/"
}

live_glob_copy() { # directory, glob, destination directory inside the initramfs
    local dir=$1 pattern=$2 dst=$3 file base
    while IFS= read -r file; do
        base=${file##*/}
        [[ -n ${live_seen[$base]:-} ]] && continue
        live_seen[$base]=1
        install -Dm755 "$file" "$live_initrd$dst/$base"
    done < <(compgen -G "$dir/$pattern" || true)
}

populate_live_session_stack() {
    local initrd=$1
    live_initrd=$(realpath -m "$initrd")
    live_seen=()
    live_queue=()

    mkdir -p "$live_initrd/usr/lib" "$live_initrd/usr/share"

    local binary
    for binary in /usr/bin/python3 /usr/bin/cage /usr/bin/foot; do
        live_enqueue_binary "$binary"
    done
    live_drain_dependencies

    local interpreter loader
    interpreter=$(readelf -l "$live_initrd/usr/bin/python3" |
        awk '/interpreter/ { print $NF }' | tr -d '[]')
    [[ -n $interpreter ]] || live_die "cannot determine the ELF interpreter."
    loader=$(readlink -f "$interpreter")
    [[ -f $loader ]] || live_die "missing $interpreter on the build host."
    install -Dm755 "$loader" "$live_initrd$interpreter"

    # Python runtime and PyGObject (Debian and site-packages layouts).
    local python_version site
    python_version=$(/usr/bin/python3 -c 'import sys; print(f"{sys.version_info[0]}.{sys.version_info[1]}")')
    live_tree "/usr/lib/python$python_version" "/usr/lib/python$python_version"
    for site in /usr/lib/python3/dist-packages \
        "/usr/local/lib/python$python_version/dist-packages" \
        "/usr/lib/python$python_version/site-packages"; do
        if [[ -d $site/gi ]]; then
            live_tree "$site/gi" "$site/gi"
        fi
    done
    live_tree /usr/share/glib-2.0 /usr/share/glib-2.0
    local typelibs
    for typelibs in /usr/lib/girepository-1.0 /usr/lib/x86_64-linux-gnu/girepository-1.0; do
        if [[ -d $typelibs ]]; then
            live_tree "$typelibs" "$typelibs"
        fi
    done

    # udev tags input devices so libinput can find the keyboard and mouse.
    live_enqueue_binary /usr/lib/systemd/systemd-udevd
    live_enqueue_binary /usr/bin/udevadm
    if [[ -d /usr/lib/udev ]]; then
        live_tree /usr/lib/udev /usr/lib/udev
    fi
    if [[ -f /etc/udev/udev.conf ]]; then
        install -Dm644 /etc/udev/udev.conf "$live_initrd/etc/udev/udev.conf"
    fi
    if [[ -d /usr/share/libinput ]]; then
        live_tree /usr/share/libinput /usr/share/libinput
    fi

    # GIO needs the MIME database; without it gdk-pixbuf cannot recognize
    # any image format and every icon fails to load.
    if [[ -d /usr/share/mime ]]; then
        live_tree /usr/share/mime /usr/share/mime
    fi

    # Fonts, icons, locales, terminfo and keyboard data.
    live_tree /etc/fonts /etc/fonts
    live_tree /usr/share/fonts /usr/share/fonts
    live_tree /usr/share/icons/Adwaita /usr/share/icons/Adwaita
    live_tree /usr/share/X11/xkb /usr/share/X11/xkb
    if [[ -d /usr/lib/locale/C.utf8 ]]; then
        live_tree /usr/lib/locale/C.utf8 /usr/lib/locale/C.utf8
    fi
    if [[ -d /usr/share/terminfo/f ]]; then
        mkdir -p "$live_initrd/usr/share/terminfo/f" "$live_initrd/usr/share/terminfo/x"
        cp -a /usr/share/terminfo/f/foot* "$live_initrd/usr/share/terminfo/f/" 2>/dev/null || true
        cp -a /usr/share/terminfo/x/xterm* "$live_initrd/usr/share/terminfo/x/" 2>/dev/null || true
    fi
    mkdir -p "$live_initrd/etc/xdg/foot"
    cat >"$live_initrd/etc/xdg/foot/foot.ini" <<'FOOTINI'
[main]
font=DejaVu Sans Mono:size=10

[tweak]
font-monospace-warn=no
FOOTINI
    local pixbuf
    for pixbuf in /usr/lib/x86_64-linux-gnu/gdk-pixbuf-2.0 /usr/lib/gdk-pixbuf-2.0; do
        if [[ -d $pixbuf ]]; then
            live_tree "$pixbuf" "$pixbuf"
        fi
    done

    # Mesa and its drivers are loaded at runtime, so ldd cannot see them.
    # The GLVND loader needs Mesa's vendor library and its JSON description.
    local libdir
    for libdir in /usr/lib/x86_64-linux-gnu /usr/lib; do
        [[ -d $libdir ]] || continue
        live_glob_copy "$libdir" 'libEGL.so*' "$libdir"
        live_glob_copy "$libdir" 'libEGL_mesa.so*' "$libdir"
        live_glob_copy "$libdir" 'libGLX_mesa.so*' "$libdir"
        live_glob_copy "$libdir" 'libGLESv2.so*' "$libdir"
        live_glob_copy "$libdir" 'libgbm.so*' "$libdir"
        live_glob_copy "$libdir" 'libgallium*' "$libdir"
        live_glob_copy "$libdir" 'libglapi.so*' "$libdir"
        if [[ -d $libdir/dri ]]; then
            live_tree "$libdir/dri" "$libdir/dri"
        fi
    done
    if [[ -d /usr/share/glvnd ]]; then
        live_tree /usr/share/glvnd /usr/share/glvnd
    fi

    # Typelibs name their libraries only as strings, so those libraries are
    # never linked by anything we copied. Resolve them explicitly.
    local typelib shlib libdir
    while IFS= read -r typelib; do
        while IFS= read -r shlib; do
            for libdir in /usr/lib/x86_64-linux-gnu /usr/lib /lib/x86_64-linux-gnu; do
                [[ -e $libdir/$shlib ]] || continue
                [[ -n ${live_seen[$shlib]:-} ]] && break
                live_seen[$shlib]=1
                install -Dm755 "$(readlink -f "$libdir/$shlib")" "$live_initrd$libdir/$shlib"
                live_queue+=("$libdir/$shlib")
                break
            done
        done < <(strings "$typelib" | grep -E '^lib[^/]+\.so(\.[0-9]+)*$' | sort -u)
    done < <(find "$live_initrd/usr/lib" -name '*.typelib')

    # Resolve dependencies of extension modules, loaders, udev helpers and
    # Mesa as well.
    live_enqueue_tree_libs /usr/lib
    local helper
    while IFS= read -r helper; do
        live_queue+=("${helper#"$live_initrd"}")
    done < <(find "$live_initrd/usr/lib/udev" -maxdepth 1 -type f -perm -u+x 2>/dev/null)
    live_drain_dependencies
}
