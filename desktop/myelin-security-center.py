#!/usr/bin/env python3
"""MyelinOS Native GTK4 Security Center (§28.2, §52)."""
import json
import subprocess
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GLib, Gtk

APP_ID = "org.myelinos.SecurityCenter"

PURE_DARK_CSS = """
window {
    background-color: #09090B;
    color: #F4F4F5;
}
headerbar {
    background-color: #0D0D10;
    color: #F4F4F5;
    border-bottom: 1px solid #27272A;
}
notebook > header {
    background-color: #0D0D10;
    border-bottom: 1px solid #27272A;
}
notebook > stack {
    background-color: #09090B;
}
list, listbox, textview, textview text {
    background-color: #111114;
    color: #F4F4F5;
}
entry, dropdown > button {
    background-color: #111114;
    color: #F4F4F5;
    border: 1px solid #27272A;
}
button {
    background-color: #18181D;
    color: #F4F4F5;
    border: 1px solid #27272A;
}
button.suggested-action {
    background-color: #2563EB;
    border-color: #3B82F6;
    color: #FFFFFF;
}
button.destructive-action {
    background-color: #7F1D1D;
    border-color: #EF4444;
    color: #FFFFFF;
}
"""


def read_default_tier() -> str:
    for path in (Path("/etc/myelin/default-tier"), Path.home() / ".config" / "myelin" / "default-tier"):
        if path.is_file():
            val = path.read_text(encoding="utf-8").strip().lower()
            if val in ("standard", "strict", "degraded"):
                return val
    return "standard"


def run_json(args: list[str]) -> tuple[bool, object]:
    try:
        res = subprocess.run(args, capture_output=True, text=True, timeout=5)
        if res.returncode == 0 and res.stdout.strip():
            return True, json.loads(res.stdout)
        return False, res.stderr.strip() or f"exit {res.returncode}"
    except Exception as exc:
        return False, str(exc)


def run_text(args: list[str]) -> tuple[bool, str]:
    try:
        res = subprocess.run(args, capture_output=True, text=True, timeout=5)
        out = (res.stdout or "") + (res.stderr or "")
        return res.returncode == 0, out.strip()
    except Exception as exc:
        return False, str(exc)


class SecurityCenterWindow(Gtk.ApplicationWindow):
    def __init__(self, app: Gtk.Application):
        super().__init__(application=app, title="MyelinOS Security Center")
        self.set_default_size(940, 660)

        header = Gtk.HeaderBar()
        self.set_titlebar(header)

        refresh_btn = Gtk.Button(label="Refresh")
        refresh_btn.connect("clicked", lambda _b: self.refresh_all())
        header.pack_start(refresh_btn)

        create_btn = Gtk.Button(label="+ New Domain")
        create_btn.add_css_class("suggested-action")
        create_btn.connect("clicked", self.on_new_domain_clicked)
        header.pack_end(create_btn)

        self.status_bar = Gtk.Label(label="Ready", xalign=0)
        self.status_bar.set_margin_start(12)
        self.status_bar.set_margin_end(12)
        self.status_bar.set_margin_bottom(8)

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        for side in ("top", "start", "end"):
            getattr(root, f"set_margin_{side}")(12)

        notebook = Gtk.Notebook()
        notebook.set_vexpand(True)

        # Tab 1: Active Dynamic Domains & Mitigation Controls
        domains_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        domains_page.set_margin_top(8)
        self.domain_list = Gtk.ListBox()
        self.domain_list.set_selection_mode(Gtk.SelectionMode.NONE)
        sw_domains = Gtk.ScrolledWindow()
        sw_domains.set_vexpand(True)
        sw_domains.set_child(self.domain_list)
        domains_page.append(sw_domains)
        notebook.append_page(domains_page, Gtk.Label(label="Dynamic Domains"))

        # Tab 2: Kernel Isolation & Hardening Status
        iso_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        iso_page.set_margin_top(8)
        self.probe_view = Gtk.TextView(editable=False, monospace=True)
        self.probe_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        sw_iso = Gtk.ScrolledWindow()
        sw_iso.set_vexpand(True)
        sw_iso.set_child(self.probe_view)
        iso_page.append(sw_iso)
        notebook.append_page(iso_page, Gtk.Label(label="Isolation & Hardening"))

        # Tab 3: Security Alerts, Audit & Recovery Snapshots
        audit_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        audit_page.set_margin_top(8)
        bundle_btn = Gtk.Button(label="Export Sanitized Support Bundle")
        bundle_btn.set_halign(Gtk.Align.START)
        bundle_btn.connect("clicked", self.on_export_bundle)
        audit_page.append(bundle_btn)
        self.audit_view = Gtk.TextView(editable=False, monospace=True)
        self.audit_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        sw_audit = Gtk.ScrolledWindow()
        sw_audit.set_vexpand(True)
        sw_audit.set_child(self.audit_view)
        audit_page.append(sw_audit)
        notebook.append_page(audit_page, Gtk.Label(label="Audit & Snapshots"))

        # Tab 4: Agents, Projects & Event Timeline (§28.2)
        events_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        events_page.set_margin_top(8)
        self.events_view = Gtk.TextView(editable=False, monospace=True)
        self.events_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        sw_events = Gtk.ScrolledWindow()
        sw_events.set_vexpand(True)
        sw_events.set_child(self.events_view)
        events_page.append(sw_events)
        notebook.append_page(events_page, Gtk.Label(label="Agents & Events"))

        # Tab 5: Network, Boot Integrity & Updates (§28.2)
        net_page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        net_page.set_margin_top(8)
        tier_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        tier_bar.append(Gtk.Label(label="Default Isolation Tier:", xalign=0))
        self.default_tier_dd = Gtk.DropDown.new_from_strings(["standard", "strict", "degraded"])
        cur_tier = read_default_tier()
        self.default_tier_dd.set_selected(["standard", "strict", "degraded"].index(cur_tier))
        tier_bar.append(self.default_tier_dd)
        save_tier_btn = Gtk.Button(label="Apply Default Tier")
        save_tier_btn.add_css_class("suggested-action")
        save_tier_btn.connect("clicked", self.on_save_default_tier)
        tier_bar.append(save_tier_btn)
        net_page.append(tier_bar)
        self.net_view = Gtk.TextView(editable=False, monospace=True)
        self.net_view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        sw_net = Gtk.ScrolledWindow()
        sw_net.set_vexpand(True)
        sw_net.set_child(self.net_view)
        net_page.append(sw_net)
        notebook.append_page(net_page, Gtk.Label(label="Network & Boot Integrity"))

        root.append(notebook)
        root.append(self.status_bar)
        self.set_child(root)

        self.refresh_all()
        GLib.timeout_add_seconds(5, self._auto_refresh)

    def _auto_refresh(self) -> bool:
        self.refresh_all()
        return True

    def refresh_all(self) -> None:
        self.refresh_domains()
        self.refresh_isolation()
        self.refresh_audit()
        self.refresh_events()
        self.refresh_network_and_integrity()

    def refresh_domains(self) -> None:
        while (child := self.domain_list.get_first_child()) is not None:
            self.domain_list.remove(child)

        ok, data = run_json(["/usr/bin/myelin", "domain", "list", "--json"])
        if not ok:
            row = Gtk.Label(label=f"Domain query unavailable: {data}", xalign=0)
            row.set_margin_top(8)
            row.set_margin_start(8)
            self.domain_list.append(row)
            return

        domains = data if isinstance(data, list) else []
        if not domains:
            empty = Gtk.Label(
                label="No active security domains yet. Click '+ New Domain' to launch an isolated domain.",
                xalign=0,
            )
            empty.set_margin_top(12)
            empty.set_margin_start(12)
            self.domain_list.append(empty)
            return

        for d in domains:
            did = str(d.get("id", ""))
            spec = d.get("spec", {})
            label = spec.get("label", "<unnamed>")
            tier = spec.get("requested_tier", "Standard")
            desired = d.get("desired_state", "?")
            actual = d.get("actual_state", "?")
            net = spec.get("network_mode", "DefaultDeny")
            canary = d.get("last_canary") or {}
            canary_txt = (
                "PASS" if canary.get("passed") else ("FAIL" if canary else "UNCHECKED")
            )

            box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            for side in ("top", "bottom", "start", "end"):
                getattr(box, f"set_margin_{side}")(8)

            info = Gtk.Label(
                label=f"{label}  [{did}]\nTier: {tier} | Desired: {desired} | Actual: {actual} | Net: {net} | Canary: {canary_txt}",
                xalign=0,
            )
            info.set_hexpand(True)
            box.append(info)

            for btn_lbl, action in (
                ("Canary", "canary"),
                ("Quarantine", "quarantine"),
                ("Snapshot", "snapshot"),
                ("Restore", "restore"),
                ("Freeze", "freeze"),
                ("Resume", "resume"),
                ("Terminate", "terminate"),
            ):
                b = Gtk.Button(label=btn_lbl)
                if action == "terminate":
                    b.add_css_class("destructive-action")
                b.connect("clicked", self._on_domain_action, did, action)
                box.append(b)

            self.domain_list.append(box)

    def _on_domain_action(self, _btn, did: str, action: str) -> None:
        ok, out = run_text(["/usr/bin/myelin", "domain", action, did])
        self.status_bar.set_text(out if out else ("OK" if ok else "Failed"))
        self.refresh_all()

    def on_new_domain_clicked(self, _btn) -> None:
        dialog = Gtk.Window(transient_for=self, modal=True, title="Create Isolated Domain")
        dialog.set_default_size(380, 180)
        vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        for side in ("top", "bottom", "start", "end"):
            getattr(vbox, f"set_margin_{side}")(16)

        lbl = Gtk.Label(label="Domain Label:", xalign=0)
        entry = Gtk.Entry(placeholder_text="e.g. browser-sandbox")
        tier_lbl = Gtk.Label(label="Security Tier:", xalign=0)
        tier_dd = Gtk.DropDown.new_from_strings(["standard", "strict", "degraded"])
        cur_tier = read_default_tier()
        tier_dd.set_selected(["standard", "strict", "degraded"].index(cur_tier))
        degraded_cb = Gtk.CheckButton(
            label="Allow degraded fallback if kernel controls are unavailable",
            active=(cur_tier == "degraded"),
        )

        submit = Gtk.Button(label="Create & Provision")
        submit.add_css_class("suggested-action")

        def do_create(_b):
            name = entry.get_text().strip() or "sandbox-domain"
            tier_item = tier_dd.get_selected_item()
            tier = tier_item.get_string() if tier_item else "standard"
            cmd = ["/usr/bin/myelin", "domain", "create", name, "--tier", tier]
            if degraded_cb.get_active() or tier == "degraded":
                cmd.append("--allow-degraded")
            ok, out = run_text(cmd)
            self.status_bar.set_text(out if out else ("Created" if ok else "Failed"))
            dialog.close()
            self.refresh_all()

        submit.connect("clicked", do_create)
        for w in (lbl, entry, tier_lbl, tier_dd, degraded_cb, submit):
            vbox.append(w)
        dialog.set_child(vbox)
        dialog.present()

    def refresh_isolation(self) -> None:
        lines = ["=== Kernel Backend Capabilities (myelin probe) ==="]
        ok, data = run_json(["/usr/bin/myelin", "probe", "--json"])
        if ok and isinstance(data, dict):
            for k, v in data.items():
                lines.append(f"  {k:<22}: {v}")
        else:
            lines.append(f"  Probe error: {data}")

        lines.append("\n=== Daemon Status (myelind) ===")
        ok_d, d_out = run_text(["/usr/bin/myelin", "daemon-status"])
        lines.append(f"  {d_out}")

        lines.append("\n=== Kernel Hardening (/etc/sysctl.d/99-myelin-hardening.conf) ===")
        hardening = Path("/etc/sysctl.d/99-myelin-hardening.conf")
        if hardening.is_file():
            lines.extend("  " + ln for ln in hardening.read_text(encoding="utf-8").splitlines())
        else:
            lines.append("  Not applied yet.")

        self.probe_view.get_buffer().set_text("\n".join(lines))

    def refresh_audit(self) -> None:
        lines = ["=== Tamper-Evident Audit Chain ==="]
        _ok, a_out = run_text(["/usr/bin/myelin", "verify-audit"])
        lines.append(f"  {a_out}")

        lines.append("\n=== Immutable Store Verification ===")
        _ok_s, s_out = run_text(["/usr/bin/myelin", "pkg", "verify"])
        lines.append(f"  {s_out}")

        lines.append("\n=== Btrfs / Timeshift Snapshot Status ===")
        ts_cfg = Path("/etc/timeshift/timeshift.json")
        if ts_cfg.is_file():
            lines.append("  Timeshift Btrfs mode configured (/etc/timeshift/timeshift.json)")
        ok_b, b_out = run_text(["/sbin/btrfs", "subvolume", "list", "/"])
        if ok_b and b_out:
            lines.extend("  " + ln for ln in b_out.splitlines()[:20])
        else:
            lines.append("  Btrfs subvolumes: none or root is non-Btrfs")

        self.audit_view.get_buffer().set_text("\n".join(lines))

    def on_export_bundle(self, _btn) -> None:
        ok, out = run_text(["/usr/bin/myelin", "support-bundle"])
        if ok:
            dest = Path.home() / ".config" / "myelin" / "support-bundle.json"
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_text(out + "\n", encoding="utf-8")
            self.status_bar.set_text(f"Exported sanitized support bundle to {dest}")
        else:
            self.status_bar.set_text(f"Support bundle export failed: {out}")

    def refresh_events(self) -> None:
        lines = ["=== Platform Event Timeline (myelin events) ==="]
        _ok, e_out = run_text(["/usr/bin/myelin", "events"])
        lines.append(e_out or "  No events recorded yet.")
        lines.append("\n=== Registered Projects ===")
        _ok_p, p_out = run_text(["/usr/bin/myelin", "project", "list"])
        lines.append(p_out or "  None")
        self.events_view.get_buffer().set_text("\n".join(lines))

    def on_save_default_tier(self, _btn) -> None:
        item = self.default_tier_dd.get_selected_item()
        tier = item.get_string() if item else "standard"
        for target in (Path("/etc/myelin/default-tier"), Path.home() / ".config" / "myelin" / "default-tier"):
            try:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(tier + "\n", encoding="utf-8")
                self.status_bar.set_text(f"Saved default tier '{tier}' to {target}")
                self.refresh_network_and_integrity()
                return
            except OSError:
                continue
        self.status_bar.set_text(f"Unable to write default tier '{tier}'")

    def refresh_network_and_integrity(self) -> None:
        lines = ["=== Boot & Platform Integrity ==="]
        efi = Path("/sys/firmware/efi").exists()
        tpm = Path("/dev/tpmrm0").exists() or Path("/dev/tpm0").exists()
        tier = read_default_tier()
        lines.append(f"  UEFI Firmware      : {'Yes' if efi else 'Legacy BIOS'}")
        lines.append(f"  TPM 2.0 Device     : {'Present' if tpm else 'Not detected'}")
        lines.append(f"  Default Domain Tier: {tier}")
        lines.append("\n=== Active Platform Sockets (/run/myelin) ===")
        sock_dir = Path("/run/myelin")
        if sock_dir.is_dir():
            for p in sorted(sock_dir.iterdir()):
                lines.append(f"  {p}")
        else:
            lines.append("  /run/myelin not initialized")
        self.net_view.get_buffer().set_text("\n".join(lines))


def on_activate(app: Gtk.Application) -> None:
    display = Gdk.Display.get_default()
    if display is not None:
        provider = Gtk.CssProvider()
        provider.load_from_data(PURE_DARK_CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            display, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )
    win = app.get_active_window()
    if win is None:
        win = SecurityCenterWindow(app)
    win.present()


if __name__ == "__main__":
    app = Gtk.Application(application_id=APP_ID)
    app.connect("activate", on_activate)
    raise SystemExit(app.run())
