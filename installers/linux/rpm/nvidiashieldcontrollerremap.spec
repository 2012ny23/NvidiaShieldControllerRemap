# RPM spec for NvidiaShieldControllerRemap (Fedora, openSUSE, RHEL-family).
# Built by scripts/build-rpm.sh from a pre-compiled, statically linked binary staged by
# scripts/stage-linux.sh (passed as --define "stage <dir>").
%global debug_package %{nil}
%define _build_id_links none

Name:           nvidiashieldcontrollerremap
Version:        %{pkg_version}
Release:        1
Summary:        NVIDIA SHIELD controller as an Xbox-compatible controller
License:        MIT
URL:            https://github.com/2012ny23/NvidiaShieldControllerRemap
Requires:       acl
Requires:       systemd
# The package is called systemd-udev on Fedora and udev on openSUSE.
Requires:       /usr/bin/udevadm

%description
Background service that reads the NVIDIA SHIELD controller (2017 over USB or
Bluetooth, 2015 over USB), presents an Xbox 360-compatible virtual controller (uinput, xpad-compatible) to
games, Steam and Proton, and hides the physical controller so games see one controller.

%install
cp -a %{stage}/. %{buildroot}/

%files
/usr/bin/nvidiashieldcontrollerremap
/usr/lib/systemd/system/nvidiashieldcontrollerremap.service
/usr/lib/udev/rules.d/69-nvidiashieldcontrollerremap.rules
/usr/lib/udev/rules.d/99-nvidiashieldcontrollerremap-late.rules
/usr/lib/modprobe.d/nvidiashieldcontrollerremap.conf
/usr/lib/modules-load.d/nvidiashieldcontrollerremap.conf
/usr/lib/sysusers.d/nvidiashieldcontrollerremap.conf
%dir /etc/nvidiashieldcontrollerremap
%config(noreplace) /etc/nvidiashieldcontrollerremap/config.toml
%doc /usr/share/doc/nvidiashieldcontrollerremap
%license /usr/share/licenses/nvidiashieldcontrollerremap/LICENSE

%pre
if command -v systemd-sysusers >/dev/null 2>&1; then
    echo 'u nvidiashieldcontrollerremap - "NvidiaShieldControllerRemap controller service" - -' | systemd-sysusers - || :
fi
getent passwd nvidiashieldcontrollerremap >/dev/null || \
    useradd --system --user-group --no-create-home --home-dir / --shell /sbin/nologin \
            --comment "NvidiaShieldControllerRemap controller service" nvidiashieldcontrollerremap || :

%post
modprobe uinput >/dev/null 2>&1 || :
udevadm control --reload-rules >/dev/null 2>&1 || :
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload >/dev/null 2>&1 || :
    systemctl enable nvidiashieldcontrollerremap.service >/dev/null 2>&1 || :
    systemctl restart nvidiashieldcontrollerremap.service >/dev/null 2>&1 || :
fi

%preun
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ]; then
    # Stopping runs `nvidiashieldcontrollerremap linux-restore`: the controller is usable by apps again.
    systemctl disable --now nvidiashieldcontrollerremap.service >/dev/null 2>&1 || :
fi

%postun
udevadm control --reload-rules >/dev/null 2>&1 || :
if [ "$1" -eq 0 ]; then
    rm -f /run/nvidiashieldcontrollerremap/active /run/nvidiashieldcontrollerremap/hide-physical
    udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=input >/dev/null 2>&1 || :
    setfacl -x u:nvidiashieldcontrollerremap /dev/uinput >/dev/null 2>&1 || :
    rm -rf /var/log/nvidiashieldcontrollerremap
fi
[ -d /run/systemd/system ] && systemctl daemon-reload >/dev/null 2>&1 || :
if [ "$1" -ge 1 ] && [ -d /run/systemd/system ]; then
    systemctl try-restart nvidiashieldcontrollerremap.service >/dev/null 2>&1 || :
fi
