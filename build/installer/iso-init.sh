#!/bin/sh
set -eu
export PATH=/bin:/sbin
mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t tmpfs tmpfs /run
mkdir -p /run/media /run/target

attempt=0
while [ "$attempt" -lt 20 ]; do
    device=$(/sbin/blkid -c /dev/null -L MYELINOS_ISO 2>/dev/null || :)
    if [ -n "$device" ] && mount -t iso9660 -o ro "$device" /run/media; then
        break
    fi
    attempt=$((attempt + 1))
    sleep 1
done
if [ ! -f /run/media/myelinos.tar.zst ]; then
    printf 'Installation media unavailable. Power off and check the boot device.\n'
else
    export MYELIN_MEDIA_DEVICE="$device"
    setsid cttyhack /bin/sh /stage-one.sh || printf '\nInstallation failed. Review the console output.\n'
fi
printf '\nPress Enter to power off.\n'
read -r _ || :
poweroff -f
while :; do sleep 3600; done
