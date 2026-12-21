# RPM spec for ShieldAsXbox (Fedora, openSUSE, RHEL-family).
# Built by scripts/build-rpm.sh from a pre-compiled, statically linked binary staged by
# scripts/stage-linux.sh (passed as --define "stage <dir>").
%global debug_package %{nil}
%define _build_id_links none

Name:           shieldasxbox
Version:        %{pkg_version}
Release:        1
Summary:        NVIDIA SHIELD controller as an Xbox-compatible controller
License:        MIT
URL:            https://github.com/yekkarneil-coder/ShieldAsXbox
Requires:       acl
Requires:       systemd
Requires:       systemd-udev

%description
Background service that reads the NVIDIA SHIELD controller (2017, P2920) over USB or
Bluetooth, presents an Xbox 360-compatible virtual controller (uinput, xpad-compatible) to
games, Steam and Proton, and hides the physical controller so games see one controller.

%install
cp -a %{stage}/. %{buildroot}/

%files
/usr/bin/shieldasxbox
/usr/lib/systemd/system/shieldasxbox.service
/usr/lib/udev/rules.d/69-shieldasxbox.rules
/usr/lib/udev/rules.d/99-shieldasxbox-late.rules
/usr/lib/modprobe.d/shieldasxbox.conf
/usr/lib/modules-load.d/shieldasxbox.conf
/usr/lib/sysusers.d/shieldasxbox.conf
%dir /etc/shieldasxbox
%config(noreplace) /etc/shieldasxbox/config.toml
%doc /usr/share/doc/shieldasxbox
%license /usr/share/licenses/shieldasxbox/LICENSE

%pre
if command -v systemd-sysusers >/dev/null 2>&1; then
    echo 'u shieldasxbox - "ShieldAsXbox controller service" - -' | systemd-sysusers - || :
fi
getent passwd shieldasxbox >/dev/null || \
    useradd --system --user-group --no-create-home --home-dir / --shell /sbin/nologin \
            --comment "ShieldAsXbox controller service" shieldasxbox || :

%post
modprobe uinput >/dev/null 2>&1 || :
udevadm control --reload-rules >/dev/null 2>&1 || :
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload >/dev/null 2>&1 || :
    systemctl enable shieldasxbox.service >/dev/null 2>&1 || :
    systemctl restart shieldasxbox.service >/dev/null 2>&1 || :
fi

%preun
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ]; then
    # Stopping runs `shieldasxbox linux-restore`: the controller is usable by apps again.
    systemctl disable --now shieldasxbox.service >/dev/null 2>&1 || :
fi

%postun
udevadm control --reload-rules >/dev/null 2>&1 || :
if [ "$1" -eq 0 ]; then
    rm -f /run/shieldasxbox/active /run/shieldasxbox/hide-physical
    udevadm trigger --action=change --subsystem-match=hidraw --subsystem-match=input >/dev/null 2>&1 || :
    setfacl -x u:shieldasxbox /dev/uinput >/dev/null 2>&1 || :
    rm -rf /var/log/shieldasxbox
fi
[ -d /run/systemd/system ] && systemctl daemon-reload >/dev/null 2>&1 || :
if [ "$1" -ge 1 ] && [ -d /run/systemd/system ]; then
    systemctl try-restart shieldasxbox.service >/dev/null 2>&1 || :
fi
