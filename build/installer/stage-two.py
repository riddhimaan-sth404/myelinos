#!/usr/bin/env python3
"""Per-user first login setup for MyelinOS."""
import os
from pathlib import Path
import tempfile

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gtk

APP_ID = "org.myelinos.Setup"
config_home = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
setup_state = config_home / "myelin" / "setup-v1"


def save_setup(device_label):
    setup_state.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=setup_state.parent, delete=False
    ) as pending:
        temporary = Path(pending.name)
        try:
            pending.write(device_label + "\n")
            pending.flush()
            os.fsync(pending.fileno())
            os.replace(temporary, setup_state)
        finally:
            temporary.unlink(missing_ok=True)


def activate(app):
    if app.get_active_window():
        app.get_active_window().present()
        return
    window = Gtk.ApplicationWindow(application=app, title="Set up MyelinOS")
    window.set_default_size(420, 210)
    fields = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
    for side in ("top", "bottom", "start", "end"):
        getattr(fields, f"set_margin_{side}")(24)
    window.set_child(fields)
    label = Gtk.Label(label="Device nickname", xalign=0)
    name = Gtk.Entry(max_length=64, activates_default=True)
    name.set_placeholder_text("Optional")
    label.set_mnemonic_widget(name)
    status = Gtk.Label(xalign=0, wrap=True)
    button = Gtk.Button(label="Finish setup", halign=Gtk.Align.END)
    button.add_css_class("suggested-action")
    window.set_default_widget(button)
    for widget in (label, name, status, button):
        fields.append(widget)

    def finish(_button):
        try:
            save_setup(name.get_text().strip())
        except OSError as error:
            status.set_text(f"Could not save setup: {error.strerror}")
            return
        window.close()

    button.connect("clicked", finish)
    window.present()


if __name__ == "__main__" and not setup_state.is_file():
    app = Gtk.Application(application_id=APP_ID)
    app.connect("activate", activate)
    raise SystemExit(app.run())
