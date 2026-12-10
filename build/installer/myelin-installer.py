#!/usr/bin/env python3
"""MyelinOS Unified Live Installer (GTK4).

A single-file GTK4 application so the ISO pipeline can keep installing one
entrypoint. The file is organised in layers: design tokens, pure helpers,
system actions, reusable widgets, and the wizard window.
"""
import json
import math
import os
import platform
import pty
import re
import shutil
import signal
import subprocess
import threading
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from string import Template

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, GLib, Gtk, Pango

APP_ID = "org.myelinos.Installer"
config_home = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")

NICK_RE = re.compile(r"^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$")
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
RESERVED_NAMES = {"localhost", "localdomain", "localhost.localdomain"}


# ---------------------------------------------------------------------------
# Design tokens
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Tokens:
    canvas: str = "#09090B"
    canvas_mid: str = "#111114"
    slate: str = "#18181D"
    glass: str = "#111115"
    hairline: str = "#27272A"
    text: str = "#F4F4F5"
    muted: str = "#A1A1AA"
    cyan: str = "#3B82F6"
    violet: str = "#3B82F6"
    blue: str = "#2563EB"
    success: str = "#10B981"
    warning: str = "#F59E0B"
    danger: str = "#EF4444"


T = Tokens()

ACCENTS = [
    ("blue", "#3B82F6"),
    ("teal", "#14B8A6"),
    ("green", "#22C55E"),
    ("yellow", "#EAB308"),
    ("orange", "#F97316"),
    ("red", "#EF4444"),
    ("pink", "#EC4899"),
    ("purple", "#A855F7"),
    ("slate", "#64748B"),
]


_CSS_TEMPLATE = Template(
    """
window {
    background-color: $canvas;
    color: $text;
    font-family: "Adwaita Sans", "Inter", "Cantarell", "Noto Sans", sans-serif;
    font-size: 14px;
}

.myelin-root {
    background-color: transparent;
}

.myelin-canvas-base {
    background-color: $canvas;
}

.myelin-brand-slot {
    min-height: 36px;
    padding: 2px 4px 6px 4px;
    border-bottom: 1px solid $hairline;
}

.myelin-brand-title {
    font-size: 15px;
    font-weight: 700;
    color: $text;
}

.myelin-brand-sub {
    font-size: 11px;
    color: $muted;
}

.myelin-dot {
    min-width: 18px;
    min-height: 18px;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.25);
}

.myelin-shell {
    background-color: $canvas_mid;
    border: 1px solid $hairline;
    border-radius: 14px;
}

.myelin-left-pane {
    background-color: #0D0D10;
    border-right: 1px solid $hairline;
    border-top-left-radius: 14px;
    border-bottom-left-radius: 14px;
    padding: 18px 14px;
}

.myelin-stepper {
    padding: 4px 0;
}

.myelin-step-row {
    background-color: transparent;
    border-radius: 10px;
    padding: 8px 10px;
    border: 1px solid transparent;
    transition: all 140ms ease;
}

.myelin-step-row:hover {
    background-color: #16161B;
    border-color: #27272A;
}

.myelin-step-row-active {
    background-color: #181820;
    border-color: $blue;
}

.myelin-step-row-done {
    background-color: #111614;
    border-color: #1E2E26;
}

.myelin-step-badge {
    min-width: 24px;
    min-height: 24px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
    background-color: #18181B;
    border: 1px solid #27272A;
    color: $muted;
}

.myelin-step-badge-active {
    background-color: $blue;
    border-color: $blue;
    color: #FFFFFF;
}

.myelin-step-badge-done {
    background-color: #064E3B;
    border-color: $success;
    color: #A7F3D0;
}

.myelin-step-title {
    font-size: 13px;
    font-weight: 700;
    color: $muted;
}

.myelin-step-title-active {
    color: $text;
}

.myelin-step-title-done {
    color: #D1FAE5;
}

.myelin-step-sub {
    font-size: 11px;
    color: #7D8B99;
}

.myelin-content {
    padding: 18px 24px 8px 24px;
}

.myelin-page {
    padding: 0 2px 4px 2px;
}

.myelin-page-title {
    font-size: 27px;
    font-weight: 800;
    color: $text;
}

.myelin-page-sub {
    font-size: 14px;
    color: $muted;
}

.myelin-section-label {
    font-size: 11px;
    font-weight: 800;
    color: #7D8AA3;
}

.myelin-card {
    background-color: $glass;
    border: 1px solid $hairline;
    border-radius: 16px;
    padding: 18px;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.04),
                0 8px 24px rgba(0, 0, 0, 0.20);
}

.myelin-section-card {
    padding: 13px 18px 16px 18px;
}

.myelin-card-interactive:hover {
    background-color: rgba(26, 38, 60, 0.78);
    border-color: rgba(255, 255, 255, 0.14);
}

.myelin-card-selected {
    border-color: rgba(123, 97, 255, 0.55);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.05),
                0 0 0 1px rgba(123, 97, 255, 0.18),
                0 8px 24px rgba(0, 0, 0, 0.22);
}

.myelin-icon-tile {
    border-radius: 10px;
    background-color: rgba(123, 97, 255, 0.14);
    border: 1px solid rgba(123, 97, 255, 0.26);
    color: #C4B5FD;
}

.myelin-muted {
    color: $muted;
    font-size: 12px;
}

.myelin-section-title {
    font-size: 15px;
    font-weight: 700;
    color: $text;
}

.myelin-accent {
    color: #A5B4FC;
    font-weight: 700;
}

entry {
    background-color: rgba(8, 13, 23, 0.72);
    color: $text;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 10px;
    padding: 10px 12px;
    min-height: 22px;
    transition: all 150ms ease;
}

entry:hover {
    border-color: rgba(255, 255, 255, 0.20);
}

entry:focus {
    border-color: rgba(123, 97, 255, 0.75);
    box-shadow: 0 0 0 3px rgba(123, 97, 255, 0.16);
    background-color: rgba(10, 16, 28, 0.85);
}

entry.myelin-input-error {
    border-color: rgba(248, 113, 113, 0.70);
    box-shadow: 0 0 0 3px rgba(248, 113, 113, 0.12);
}

.myelin-float-label {
    color: #CBD5E1;
    font-size: 12px;
    font-weight: 600;
    padding-left: 2px;
}

.myelin-field-help {
    font-size: 11px;
    color: $muted;
    padding-left: 2px;
}

.myelin-field-error {
    color: $danger;
}

.myelin-field-ok {
    color: $success;
}

button {
    border-radius: 10px;
    padding: 8px 14px;
    font-weight: 600;
    transition: all 150ms ease;
}

button:focus {
    box-shadow: 0 0 0 3px rgba(123, 97, 255, 0.24);
}

.myelin-btn-primary {
    background-color: $blue;
    color: #FFFFFF;
    border: 1px solid #3B82F6;
    border-radius: 999px;
    padding: 10px 24px;
    font-weight: 700;
}

.myelin-btn-primary:hover {
    background-color: #1D4ED8;
    border-color: #60A5FA;
}

.myelin-btn-primary:active {
    background-color: #1E40AF;
}

.myelin-btn-primary:disabled {
    opacity: 0.45;
}

.myelin-btn-secondary {
    background-color: rgba(255, 255, 255, 0.05);
    color: $text;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 999px;
    padding: 9px 18px;
}

.myelin-btn-secondary:hover {
    background-color: rgba(255, 255, 255, 0.09);
    border-color: rgba(255, 255, 255, 0.20);
}

.myelin-btn-ghost {
    background-color: transparent;
    color: $muted;
    border: 1px solid transparent;
}

.myelin-btn-ghost:hover {
    background-color: rgba(255, 255, 255, 0.05);
    color: $text;
}

.myelin-icon-btn {
    background-color: transparent;
    border: 1px solid transparent;
    border-radius: 8px;
    padding: 6px;
    color: $muted;
}

.myelin-icon-btn:hover {
    background-color: rgba(255, 255, 255, 0.06);
    color: $text;
}

.myelin-footer {
    padding: 12px 24px;
    border-top: 1px solid $hairline;
    background-color: #0D0D10;
    border-bottom-right-radius: 14px;
}

.myelin-pill {
    background-color: rgba(123, 97, 255, 0.10);
    border: 1px solid rgba(123, 97, 255, 0.24);
    border-radius: 999px;
    padding: 4px 12px;
    color: #C4B5FD;
    font-size: 11px;
    font-weight: 700;
}

.myelin-pill-success {
    background-color: rgba(52, 211, 153, 0.10);
    border: 1px solid rgba(52, 211, 153, 0.26);
    color: #A7F3D0;
}

.myelin-segmented {
    background-color: rgba(255, 255, 255, 0.035);
    border: 1px solid $hairline;
    border-radius: 12px;
    padding: 3px;
}

.myelin-seg-btn {
    background-color: transparent;
    border: 1px solid transparent;
    border-radius: 9px;
    padding: 6px 12px;
    color: $muted;
    font-weight: 600;
    font-size: 12px;
}

.myelin-seg-btn:hover {
    color: $text;
    background-color: rgba(255, 255, 255, 0.04);
}

.myelin-seg-btn-selected {
    background-color: rgba(123, 97, 255, 0.16);
    border-color: rgba(123, 97, 255, 0.30);
    color: #E9E5FF;
}

.myelin-choice {
    background-color: rgba(255, 255, 255, 0.028);
    border: 1px solid $hairline;
    border-radius: 14px;
    padding: 14px;
}

.myelin-choice:hover {
    background-color: rgba(255, 255, 255, 0.05);
    border-color: rgba(255, 255, 255, 0.14);
}

.myelin-choice-selected {
    background-color: rgba(123, 97, 255, 0.10);
    border-color: rgba(123, 97, 255, 0.55);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.05),
                0 0 0 1px rgba(123, 97, 255, 0.18);
}

.myelin-choice-title {
    font-size: 14px;
    font-weight: 700;
    color: $text;
}

.myelin-choice-check {
    color: #A5B4FC;
    opacity: 0;
    transition: all 150ms ease;
}

.myelin-choice-selected .myelin-choice-check {
    opacity: 1;
}

.myelin-badge {
    background-color: rgba(0, 240, 255, 0.10);
    border: 1px solid rgba(0, 240, 255, 0.24);
    border-radius: 999px;
    padding: 1px 8px;
    color: #A5F3FC;
    font-size: 10px;
    font-weight: 700;
}

.myelin-swatch {
    min-width: 34px;
    min-height: 34px;
    border-radius: 999px;
    padding: 4px;
    background-color: rgba(255, 255, 255, 0.03);
    border: 1px solid rgba(255, 255, 255, 0.10);
}

.myelin-swatch:hover {
    border-color: rgba(255, 255, 255, 0.24);
}

.myelin-swatch-selected {
    border-color: rgba(255, 255, 255, 0.75);
    box-shadow: 0 0 0 2px rgba(123, 97, 255, 0.35);
}

.myelin-switch-row {
    padding: 10px 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.055);
}

.myelin-switch-title {
    font-size: 13px;
    font-weight: 600;
    color: $text;
}

switch {
    background-color: rgba(148, 163, 184, 0.22);
    border-radius: 999px;
    min-width: 46px;
    min-height: 26px;
    padding: 2px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    transition: all 150ms cubic-bezier(0.2, 0, 0, 1);
}

switch image {
    opacity: 0;
}

switch slider {
    background-color: #E2E8F0;
    border-radius: 999px;
    min-width: 20px;
    min-height: 20px;
    box-shadow: 0 2px 4px rgba(0, 0, 0, 0.40);
}

switch:checked {
    background-color: $blue;
    border-color: #60A5FA;
}

switch:checked slider {
    background-color: #FFFFFF;
}

checkbutton {
    color: $text;
    padding: 3px 0;
}

checkbutton check {
    border-radius: 5px;
    border: 1px solid rgba(255, 255, 255, 0.22);
    background-color: rgba(8, 13, 23, 0.80);
    min-width: 16px;
    min-height: 16px;
    transition: all 140ms ease;
}

checkbutton:hover check {
    border-color: #A5B4FC;
}

checkbutton check:checked,
checkbutton check:indeterminate {
    background-color: $violet;
    border-color: #A5B4FC;
    color: #FFFFFF;
}

.myelin-progress-phase {
    font-size: 14px;
    font-weight: 700;
    color: $text;
}

.myelin-progress-percent {
    font-size: 26px;
    font-weight: 800;
    color: $text;
}

.myelin-dl-percent {
    font-size: 12px;
    font-weight: 800;
    color: #A5F3FC;
}

progressbar.myelin-progress {
    min-height: 12px;
    padding: 0;
    margin: 0;
}

progressbar.myelin-progress trough {
    background-color: #18181D;
    border: 1px solid #27272A;
    border-radius: 999px;
    min-height: 12px;
    padding: 0;
}

progressbar.myelin-progress progress {
    background-color: #3B82F6;
    border: none;
    border-radius: 999px;
    min-height: 12px;
    margin: 0;
}

progressbar.myelin-progress-thin,
progressbar.myelin-progress-thin trough,
progressbar.myelin-progress-thin progress {
    min-height: 6px;
}

.myelin-log {
    background-color: rgba(5, 9, 16, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.07);
    border-radius: 12px;
    padding: 10px;
}

.myelin-log-title {
    font-size: 12px;
    font-weight: 700;
    color: $muted;
}

.myelin-log-badge {
    background-color: rgba(251, 191, 36, 0.14);
    border: 1px solid rgba(251, 191, 36, 0.28);
    border-radius: 999px;
    padding: 1px 7px;
    color: $warning;
    font-size: 10px;
    font-weight: 700;
}

.myelin-log-status {
    font-size: 11px;
    color: $muted;
}

textview {
    background-color: transparent;
    color: #CBD5E1;
}

textview text {
    background-color: transparent;
}

.myelin-tip-title {
    font-size: 14px;
    font-weight: 700;
    color: $text;
}

.myelin-tip-dot {
    min-width: 5px;
    min-height: 5px;
    margin: 0 1px;
    border-radius: 999px;
    background-color: rgba(255, 255, 255, 0.16);
    transition: all 200ms ease;
}

.myelin-tip-dot-active {
    background-color: $cyan;
    box-shadow: 0 0 8px rgba(0, 240, 255, 0.55);
}

.myelin-completion {
    min-width: 84px;
    min-height: 84px;
    border-radius: 999px;
    background-color: #0D261C;
    border: 1px solid $success;
}

.myelin-completion-check {
    color: $success;
}

.myelin-completion-pop {
    animation: myelin-pop 420ms cubic-bezier(0.16, 1, 0.3, 1);
}

@keyframes myelin-pop {
    0% {
        opacity: 0;
        transform: scale(0.6);
    }
    100% {
        opacity: 1;
        transform: scale(1);
    }
}

.myelin-info-banner {
    background-color: rgba(59, 130, 246, 0.10);
    border: 1px solid rgba(96, 165, 250, 0.28);
    border-radius: 12px;
    padding: 10px 14px;
    color: #BFDBFE;
    font-size: 12px;
}

.myelin-error-banner {
    background-color: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(248, 113, 113, 0.35);
    border-radius: 12px;
    padding: 10px 14px;
    color: #FECACA;
    font-size: 12px;
    font-weight: 600;
}

.myelin-warn-banner {
    background-color: rgba(251, 191, 36, 0.10);
    border: 1px solid rgba(251, 191, 36, 0.30);
    border-radius: 12px;
    padding: 10px 14px;
    color: #FDE68A;
    font-size: 12px;
}

.myelin-summary-row {
    padding: 8px 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.055);
}

.myelin-summary-label {
    font-size: 12px;
    color: $muted;
}

.myelin-summary-value {
    font-size: 13px;
    font-weight: 600;
    color: $text;
}

.myelin-chip {
    background-color: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.08);
    border-radius: 999px;
    padding: 2px 8px;
    font-size: 10px;
    color: $muted;
}

dropdown > button {
    background-color: rgba(8, 13, 23, 0.72);
    color: $text;
    border: 1px solid rgba(255, 255, 255, 0.12);
    border-radius: 10px;
    padding: 8px 12px;
}

dropdown > button:hover {
    border-color: rgba(255, 255, 255, 0.20);
}

popover > contents {
    background-color: $canvas_mid;
    border: 1px solid rgba(255, 255, 255, 0.10);
    border-radius: 12px;
    color: $text;
}

scrollbar {
    background-color: transparent;
}

scrollbar slider {
    background-color: rgba(255, 255, 255, 0.12);
    border-radius: 999px;
    min-width: 5px;
    min-height: 5px;
    margin: 2px;
}

scrollbar slider:hover {
    background-color: rgba(255, 255, 255, 0.22);
}

tooltip {
    background-color: $canvas_mid;
    color: $text;
    border: 1px solid rgba(255, 255, 255, 0.10);
    border-radius: 8px;
}

spinner {
    color: $cyan;
}

scrolledwindow {
    background-color: transparent;
}

viewport {
    background-color: transparent;
}
"""
)


def build_css(tokens: Tokens = T) -> str:
    css = _CSS_TEMPLATE.substitute(asdict(tokens))
    for name, color in ACCENTS:
        css += f"\n.myelin-dot-{name} {{ background-color: {color}; }}\n"
    return css


# ---------------------------------------------------------------------------
# Catalogues
# ---------------------------------------------------------------------------

PROFILE_CATALOG = [
    {
        "id": "gamer",
        "title": "Gamer",
        "subtitle": "Steam, Proton compatibility, performance overlays & emulation",
        "icon": "applications-games-symbolic",
        "subprofiles": [
            ("PC Gaming Core", "Steam, GameMode, MangoHud & Gamescope", ["steam", "gamemode", "mangohud", "gamescope"]),
            ("Proton & Compatibility", "Wine, Winetricks & Vulkan ICD loaders", ["wine", "winetricks", "vulkan-icd-loader", "lib32-vulkan-icd-loader"]),
            ("Emulation & Launchers", "Lutris, RetroArch & Bottles", ["lutris", "retroarch", "bottles"]),
        ],
    },
    {
        "id": "programmer",
        "title": "Programmer",
        "subtitle": "Compilers, toolchains, IDEs, containers & databases",
        "icon": "applications-engineering-symbolic",
        "subprofiles": [
            ("Systems & Toolchains", "GCC, Clang, Rust, Go, Python, CMake, Ninja, GDB & LLDB", ["gcc", "clang", "rust", "go", "python", "cmake", "ninja", "gdb", "lldb"]),
            ("Editors, IDEs & CLI", "Neovim, Zed, VS Code, Git, ripgrep, fd & tmux", ["neovim", "zed", "code", "git", "ripgrep", "fd", "tmux"]),
            ("Containers & DevOps", "Podman, Buildah, kubectl, Helm & Docker Compose", ["podman", "buildah", "kubectl", "helm", "docker-compose"]),
            ("Web & Databases", "Node.js, npm, PostgreSQL & SQLite", ["nodejs", "npm", "postgresql", "sqlite"]),
        ],
    },
    {
        "id": "creator",
        "title": "Creator & Media",
        "subtitle": "2D/3D graphics, video editing, streaming & audio",
        "icon": "applications-multimedia-symbolic",
        "subprofiles": [
            ("2D & 3D Graphics", "GIMP, Inkscape, Blender & Krita", ["gimp", "inkscape", "blender", "krita"]),
            ("Video & Audio Studio", "OBS Studio, Kdenlive, Audacity & FFmpeg", ["obs-studio", "kdenlive", "audacity", "ffmpeg"]),
        ],
    },
    {
        "id": "security",
        "title": "Security & Research",
        "subtitle": "Packet inspection, reverse engineering & sandboxing",
        "icon": "security-high-symbolic",
        "subprofiles": [
            ("Network Analysis", "Wireshark, Nmap, tcpdump & strace", ["wireshark-qt", "nmap", "tcpdump", "strace"]),
            ("Reverse Engineering & Sandbox", "Radare2, Ghidra, Bubblewrap & Firejail", ["radare2", "ghidra", "bubblewrap", "firejail"]),
        ],
    },
    {
        "id": "productivity",
        "title": "Productivity & Office",
        "subtitle": "Office suite, knowledge base, browser & mail",
        "icon": "x-office-document-symbolic",
        "subprofiles": [
            ("Office & Notes", "LibreOffice Fresh & Obsidian", ["libreoffice-fresh", "obsidian"]),
            ("Web & Mail", "Firefox & Thunderbird", ["firefox", "thunderbird"]),
        ],
    },
]


@dataclass(frozen=True)
class Step:
    id: str
    title: str
    subtitle: str
    icon: str


STEPS = [
    Step("welcome", "Welcome", "Name your computer", "go-home-symbolic"),
    Step("storage", "Where to install", "Pick your drive and format", "drive-harddisk-symbolic"),
    Step("account", "Your account", "Login, password, and Git", "avatar-default-symbolic"),
    Step("appearance", "Look & region", "Theme, display, and keyboard", "preferences-desktop-symbolic"),
    Step("security", "Privacy & safety", "Isolation and recovery", "security-high-symbolic"),
    Step("profiles", "Apps & tools", "Optional software bundles", "system-software-install-symbolic"),
    Step("finish", "Ready to install", "Check your choices and start", "system-reboot-symbolic"),
]

PAGE_ICONS = {
    "Welcome to MyelinOS": "myelin-welcome-symbolic",
    "Where should we install?": "myelin-disk-symbolic",
    "Create your account": "myelin-account-symbolic",
    "Make it feel like home": "myelin-desktop-symbolic",
    "Privacy & safety": "myelin-privacy-symbolic",
    "Apps & developer tools": "myelin-software-symbolic",
    "Ready to install": "myelin-finish-symbolic",
    "Installing MyelinOS": "myelin-install-symbolic",
    "Setting up MyelinOS": "myelin-install-symbolic",
    "You're all set": "myelin-finish-symbolic",
}

SECTION_ICONS = {
    "Name this computer": "myelin-account-symbolic",
    "About this machine": "myelin-sliders-symbolic",
    "Available drives": "myelin-disk-symbolic",
    "Filesystem format": "myelin-disk-symbolic",
    "Safety check": "myelin-lock-symbolic",
    "About you": "myelin-account-symbolic",
    "Administrator access": "myelin-lock-symbolic",
    "Shell & power": "myelin-terminal-symbolic",
    "Git profile (optional)": "myelin-git-symbolic",
    "Quick extras": "myelin-sliders-symbolic",
    "Theme & color": "myelin-theme-symbolic",
    "Display": "myelin-desktop-symbolic",
    "Keyboard": "myelin-keyboard-symbolic",
    "Region & time": "myelin-desktop-symbolic",
    "Comfort": "myelin-sliders-symbolic",
    "App isolation": "myelin-privacy-symbolic",
    "Privacy": "myelin-lock-symbolic",
    "Recovery snapshots": "myelin-disk-symbolic",
    "You & your device": "myelin-account-symbolic",
    "Where to install": "myelin-disk-symbolic",
    "Look & region": "myelin-desktop-symbolic",
    "Privacy & safety": "myelin-privacy-symbolic",
    "Apps & tools": "myelin-software-symbolic",
    "Developer setup": "myelin-terminal-symbolic",
    "Using Axon (package manager)": "myelin-software-symbolic",
}

KEYBOARD_LAYOUTS = [
    ("us", "English (US)"),
    ("gb", "English (UK)"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("br", "Portuguese (Brazil)"),
    ("dvorak", "Dvorak"),
]

TIMEZONES = [
    "UTC",
    "America/New_York",
    "America/Chicago",
    "America/Los_Angeles",
    "Europe/London",
    "Europe/Berlin",
    "Asia/Kolkata",
    "Asia/Tokyo",
]

LOCALES = [
    ("en_US.UTF-8", "English (US) — UTF-8"),
    ("en_GB.UTF-8", "English (UK) — UTF-8"),
    ("de_DE.UTF-8", "German — UTF-8"),
    ("fr_FR.UTF-8", "French — UTF-8"),
    ("ja_JP.UTF-8", "Japanese — UTF-8"),
]

FEATURE_TIPS = [
    (
        "security-high-symbolic",
        "Domains, not just containers",
        "MyelinOS isolates agent workloads in dynamic domains using namespaces, cgroups and policy instead of trusting a single process boundary.",
    ),
    (
        "drive-harddisk-symbolic",
        "Recovery that stays out of your way",
        "Btrfs snapshots let you roll back a bad change without reinstalling. Enable daily recovery points here or later in the Security Center.",
    ),
    (
        "system-software-install-symbolic",
        "Meet Axon, your package manager",
        "Install, search, or roll back Arch and AUR apps cleanly with 'axon install <pkg>', 'axon search <q>', and 'axon sync' — backed by the immutable store.",
    ),
    (
        "system-software-install-symbolic",
        "Your tools, preassembled",
        "Software profiles install a coherent toolchain instead of a pile of packages, so a fresh machine is useful in minutes rather than hours.",
    ),
    (
        "security-high-symbolic",
        "Private by default",
        "No account is required, telemetry is off by default, and location services stay off until you explicitly ask for them.",
    ),
]


# ---------------------------------------------------------------------------
# Pure helpers
# ---------------------------------------------------------------------------


def validate_nickname(value: str) -> tuple[bool, str]:
    if not value:
        return True, "Optional. Used as the device hostname and shown in system settings."
    if len(value) > 63:
        return False, "Use 63 characters or fewer."
    if not NICK_RE.match(value):
        return False, "Start with a letter or digit; use letters, digits, '.', '_' or '-'."
    if value.lower() in RESERVED_NAMES:
        return False, "That name is reserved by the network stack. Pick another."
    return True, "Looks good. This name will identify your device."


USERNAME_RE = re.compile(r"^[a-z][a-z0-9_-]{0,31}$")


def validate_username(value: str) -> tuple[bool, str]:
    if not value:
        return False, "Choose a login name."
    if value == "root":
        return False, "root is not allowed as the desktop user."
    if not USERNAME_RE.match(value):
        return False, "Use 1-32 lowercase letters, digits, '_' or '-', starting with a letter."
    return True, "This will be your login name."


def password_strength(value: str) -> tuple[float, str]:
    """Rough entropy score for the password meter, from 0 to 1."""
    if not value:
        return 0.0, "Enter a password."
    pools = 0
    if re.search(r"[a-z]", value):
        pools += 26
    if re.search(r"[A-Z]", value):
        pools += 26
    if re.search(r"[0-9]", value):
        pools += 10
    if re.search(r"[^A-Za-z0-9]", value):
        pools += 33
    bits = len(value) * math.log2(max(2, pools))
    if bits < 40:
        return min(0.33, bits / 120.0), "Weak"
    if bits < 70:
        return min(0.66, bits / 120.0), "Fair"
    return min(1.0, bits / 120.0), "Strong"


@dataclass
class DiskInfo:
    path: str
    size: int
    model: str
    transport: str
    removable: bool
    partitions: int = 0
    operating_systems: list[str] = field(default_factory=list)
    partition_details: list[str] = field(default_factory=list)


def parse_disks_json(text: str) -> list[DiskInfo]:
    """Extract whole disks and their partitions from `lsblk -J` output."""
    try:
        data = json.loads(text)
    except ValueError:
        return []
    disks = []
    for device in data.get("blockdevices", []):
        if device.get("type") != "disk":
            continue
        if str(device.get("ro", "0")) in ("1", "true", "True"):
            continue
        children = device.get("children") or []
        systems = []
        details = []
        for child in children:
            c_name = child.get("name") or ""
            c_size = int(child.get("size") or 0)
            fstype = (child.get("fstype") or "").lower()
            label = (child.get("label") or "").strip()
            if fstype and fstype not in systems:
                systems.append(fstype)
            part_desc = f"{c_name} ({human_bytes(c_size)} {fstype or 'unformatted'}{f' [{label}]' if label else ''})"
            details.append(part_desc)
            for grandchild in child.get("children") or []:
                inner = (grandchild.get("fstype") or "").lower()
                if inner and inner not in systems:
                    systems.append(inner)
        disks.append(
            DiskInfo(
                path=f"/dev/{device.get('name')}",
                size=int(device.get("size") or 0),
                model=(device.get("model") or "Disk").strip(),
                transport=(device.get("tran") or "").strip(),
                removable=str(device.get("rm", "0")) in ("1", "true", "True"),
                partitions=len(children),
                operating_systems=systems,
                partition_details=details,
            )
        )
    disks.sort(key=lambda disk: disk.path)
    return disks


def live_media_disk(media: str) -> str:
    """Whole-disk name backing the mounted installation medium, if any."""
    try:
        source = subprocess.run(
            ["findmnt", "-n", "-o", "SOURCE", media],
            capture_output=True,
            text=True,
            timeout=3,
            check=False,
        ).stdout.strip()
        if not source:
            return ""
        parent = subprocess.run(
            ["lsblk", "-dnro", "PKNAME", source],
            capture_output=True,
            text=True,
            timeout=3,
            check=False,
        ).stdout.strip()
        return parent
    except (OSError, subprocess.SubprocessError):
        return ""


def list_target_disks(media: str) -> list[DiskInfo]:
    try:
        result = subprocess.run(
            ["lsblk", "-J", "-b", "-o", "NAME,TYPE,SIZE,MODEL,TRAN,RM,RO,FSTYPE,LABEL"],
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return []
    disks = parse_disks_json(result.stdout)
    excluded = live_media_disk(media)
    return [disk for disk in disks if not excluded or disk.path != f"/dev/{excluded}"]


def validate_email(value: str) -> tuple[bool, str]:
    if not value:
        return True, "Optional. Sets Git's global user.email for this account."
    if not EMAIL_RE.match(value):
        return False, "Enter a valid email address, for example jane@example.com."
    return True, "Valid email address."


def human_bytes(size: float) -> str:
    units = ("B", "KiB", "MiB", "GiB", "TiB", "PiB")
    value = float(max(0, size))
    for unit in units:
        if value < 1024 or unit == units[-1]:
            if unit == "B":
                return f"{int(value)} B"
            return f"{value:.1f} {unit}"
        value /= 1024
    return f"{value:.1f} PiB"


def format_eta(seconds: float | None) -> str:
    if seconds is None or not math.isfinite(seconds) or seconds < 0:
        return "Estimating..."
    total = int(seconds)
    if total < 60:
        return f"{total}s remaining"
    minutes, secs = divmod(total, 60)
    if minutes < 60:
        return f"{minutes}m {secs:02d}s remaining"
    hours, minutes = divmod(minutes, 60)
    return f"{hours}h {minutes:02d}m remaining"


@dataclass
class InstallEvent:
    kind: str
    text: str = ""
    package: str = ""
    index: int = 0
    total: int = 0
    fraction: float = 0.0


def parse_install_line(line: str) -> InstallEvent:
    """Turn one privileged-script output line into a structured event."""
    line = line.strip()
    if line.startswith("/sbin/tar: "):
        line = line.removeprefix("/sbin/tar: ").strip()
    elif line.startswith("tar: "):
        line = line.removeprefix("tar: ").strip()
    if line == "MYELIN_STAGE SYNC":
        return InstallEvent(kind="sync")
    if line.startswith("MYELIN_STAGE INSTALL "):
        parts = line.split(maxsplit=3)
        if len(parts) == 4 and "/" in parts[2]:
            index_s, total_s = parts[2].split("/", 1)
            try:
                return InstallEvent(
                    kind="install",
                    package=parts[3],
                    index=int(index_s),
                    total=max(1, int(total_s)),
                )
            except ValueError:
                pass
    if line.startswith("MYELIN_STAGE FAILED "):
        return InstallEvent(kind="error", text=line.removeprefix("MYELIN_STAGE FAILED "))
    if line.startswith("MYELIN_STAGE "):
        return InstallEvent(kind="stage", text=line.removeprefix("MYELIN_STAGE "))
    if line.startswith("MYELIN_EXTRACT_TOTAL "):
        try:
            return InstallEvent(kind="extract_total", total=max(1, int(line.split()[1])))
        except (IndexError, ValueError):
            pass
    if line.startswith("MYELIN_EXTRACT "):
        try:
            return InstallEvent(kind="extract", index=max(0, int(line.split()[1])))
        except (IndexError, ValueError):
            pass
    if line.startswith("MYELIN_DL "):
        parts = line.split()
        if len(parts) >= 5 and "/" in parts[1]:
            try:
                sub_i, sub_t = (int(x) for x in parts[1].split("/", 1))
                pct = min(100, max(0, int(parts[4])))
                sub_t = max(1, sub_t)
                fraction = ((max(1, sub_i) - 1) + pct / 100.0) / sub_t
                return InstallEvent(
                    kind="download",
                    text=f"{parts[2]} {parts[3]}",
                    index=max(1, sub_i),
                    total=sub_t,
                    fraction=max(0.0, min(1.0, fraction)),
                )
            except ValueError:
                pass
    if line.startswith("MYELIN_WARN "):
        return InstallEvent(kind="warn", text=line.removeprefix("MYELIN_WARN "))
    return InstallEvent(kind="log", text=line)


def compose_download_fraction(stage_index: int, stage_total: int, package_fraction: float) -> float:
    """Combine a package group's progress with the overall package list.

    `myelin pkg install` is invoked once per selected package, and each run
    reports progress within its own dependency set. This places that local
    progress inside the whole run so the download bar never restarts.
    """
    package_fraction = max(0.0, min(1.0, package_fraction))
    if stage_total <= 0:
        return package_fraction
    stage_index = max(1, min(stage_index or 1, stage_total))
    overall = ((stage_index - 1) + package_fraction) / stage_total
    return max(0.0, min(1.0, overall))


@dataclass
class StorageInfo:
    total: int = 0
    used: int = 0
    free: int = 0
    filesystem: str = ""
    device: str = ""
    btrfs: bool = False


def _read_proc_meminfo() -> tuple[int, int]:
    total = 0
    avail = 0
    free = 0
    buffers = 0
    cached = 0
    try:
        for line in Path("/proc/meminfo").read_text(encoding="utf-8", errors="replace").splitlines():
            parts = line.split()
            if len(parts) < 2:
                continue
            key = parts[0].rstrip(":")
            val_bytes = int(parts[1]) * 1024
            if key == "MemTotal":
                total = val_bytes
            elif key == "MemAvailable":
                avail = val_bytes
            elif key == "MemFree":
                free = val_bytes
            elif key == "Buffers":
                buffers = val_bytes
            elif key == "Cached":
                cached = val_bytes
    except (OSError, ValueError):
        return 0, 0
    if not avail:
        avail = free + buffers + cached
    return total, min(avail, total) if total else avail


def detect_host_label() -> str:
    invalid = {"", "(none)", "none", "localhost", "localhost.localdomain"}
    node = platform.node().strip()
    if node.lower() in invalid:
        node = ""
    if not node:
        try:
            etc_host = Path("/etc/hostname").read_text(encoding="utf-8", errors="replace").strip()
            if etc_host.lower() not in invalid:
                node = etc_host
        except OSError:
            pass
    dmi_parts: list[str] = []
    dmi_invalid = {
        "",
        "to be filled by o.e.m.",
        "system product name",
        "system manufacturer",
        "default string",
        "none",
    }
    for path in (
        Path("/sys/class/dmi/id/sys_vendor"),
        Path("/sys/class/dmi/id/product_name"),
    ):
        try:
            val = path.read_text(encoding="utf-8", errors="replace").strip()
        except OSError:
            continue
        if val.lower() not in dmi_invalid and val not in dmi_parts:
            if not dmi_parts or not val.lower().startswith(dmi_parts[0].lower()):
                dmi_parts.append(val)
    if not dmi_parts:
        try:
            dt_model = Path("/proc/device-tree/model").read_text(encoding="utf-8", errors="replace").strip("\x00 \n")
            if dt_model:
                dmi_parts.append(dt_model)
        except OSError:
            pass
    hardware = " ".join(dmi_parts).strip()
    if node and hardware:
        return f"{node} ({hardware})"
    return node or hardware or "myelinos-live"


def read_storage_info() -> StorageInfo:
    info = StorageInfo()
    try:
        result = subprocess.run(
            ["findmnt", "-n", "-o", "SOURCE,FSTYPE", "/"],
            capture_output=True,
            text=True,
            timeout=2,
            check=False,
        )
        if result.returncode == 0:
            parts = result.stdout.strip().split()
            if parts:
                info.device = parts[0]
            if len(parts) > 1:
                info.filesystem = parts[1]
    except (OSError, subprocess.SubprocessError):
        pass
    is_ephemeral_live = info.filesystem.lower() in {"", "rootfs", "tmpfs", "ramfs", "initramfs"}
    if is_ephemeral_live:
        mem_total, mem_avail = _read_proc_meminfo()
        if mem_total > 0:
            info.total = mem_total
            info.free = mem_avail
            info.used = max(0, mem_total - mem_avail)
            info.device = info.device or "Live RAM"
            info.filesystem = info.filesystem or "tmpfs"
    if info.total == 0:
        try:
            usage = shutil.disk_usage("/")
            info.total, info.used, info.free = usage.total, usage.used, usage.free
        except OSError:
            pass
    info.btrfs = info.filesystem == "btrfs" or Path("/etc/timeshift/timeshift.json").is_file()
    return info


def animations_enabled() -> bool:
    settings = Gtk.Settings.get_default()
    if settings is None:
        return True
    try:
        return bool(settings.get_property("gtk-enable-animations"))
    except TypeError:
        return True


def tabular(label: Gtk.Label) -> Gtk.Label:
    try:
        attrs = Pango.AttrList()
        attrs.insert(Pango.attr_font_features_new("tnum=1"))
        label.set_attributes(attrs)
    except (AttributeError, TypeError):
        pass
    return label


def themed_icon(name: str) -> Gtk.Image:
    display = Gdk.Display.get_default()
    if display is not None:
        theme = Gtk.IconTheme.get_for_display(display)
        if not theme.has_icon(name):
            name = "application-x-executable-symbolic"
    return Gtk.Image.new_from_icon_name(name)


# ---------------------------------------------------------------------------
# System actions
# ---------------------------------------------------------------------------


def gset(schema: str, key: str, value: str) -> None:
    subprocess.run(["/usr/bin/gsettings", "set", schema, key, value], check=False)


def gget(schema: str, key: str) -> str | None:
    """Read a key as serialised GVariant text, or None when unavailable."""
    try:
        result = subprocess.run(
            ["/usr/bin/gsettings", "get", schema, key],
            capture_output=True,
            text=True,
            timeout=3,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if result.returncode != 0:
        return None
    return result.stdout.strip() or None


# Neutralised while setup runs so the desktop cannot be reached. Values are
# serialised GVariant text accepted by `gsettings set`.
LOCKDOWN_KEYS: list[tuple[str, str, str]] = [
    ("org.gnome.mutter", "overlay-key", "''"),
    ("org.gnome.shell.keybindings", "toggle-overview", "[]"),
    ("org.gnome.shell.keybindings", "toggle-application-view", "[]"),
    ("org.gnome.shell.keybindings", "toggle-message-tray", "[]"),
    ("org.gnome.shell.keybindings", "open-application-menu", "[]"),
    ("org.gnome.desktop.interface", "enable-hot-corners", "false"),
    ("org.gnome.desktop.wm.keybindings", "switch-applications", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-applications-backward", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-windows", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-windows-backward", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-group", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-group-backward", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-panels", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-panels-backward", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-input-source", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-input-source-backward", "[]"),
    ("org.gnome.desktop.wm.keybindings", "close", "[]"),
    ("org.gnome.desktop.wm.keybindings", "minimize", "[]"),
    ("org.gnome.desktop.wm.keybindings", "maximize", "[]"),
    ("org.gnome.desktop.wm.keybindings", "panel-run-dialog", "[]"),
    ("org.gnome.desktop.wm.keybindings", "activate-window-menu", "[]"),
    ("org.gnome.desktop.wm.keybindings", "show-desktop", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-to-workspace-left", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-to-workspace-right", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-to-workspace-up", "[]"),
    ("org.gnome.desktop.wm.keybindings", "switch-to-workspace-down", "[]"),
    ("org.gnome.desktop.wm.keybindings", "move-to-workspace-left", "[]"),
    ("org.gnome.desktop.wm.keybindings", "move-to-workspace-right", "[]"),
    ("org.gnome.desktop.wm.keybindings", "move-to-workspace-up", "[]"),
    ("org.gnome.desktop.wm.keybindings", "move-to-workspace-down", "[]"),
    ("org.gnome.mutter.keybindings", "toggle-tiled-left", "[]"),
    ("org.gnome.mutter.keybindings", "toggle-tiled-right", "[]"),
    ("org.gnome.settings-daemon.plugins.media-keys", "terminal", "[]"),
    ("org.gnome.settings-daemon.plugins.media-keys", "screensaver", "[]"),
    ("org.gnome.desktop.screensaver", "lock-enabled", "false"),
    ("org.gnome.desktop.session", "idle-delay", "uint32 0"),
]


def session_lockdown_supported() -> bool:
    if os.environ.get("MYELIN_FORCE_LOCKDOWN") == "1":
        return True
    return "gnome" in os.environ.get("XDG_CURRENT_DESKTOP", "").lower()


class SessionLockdown:
    """Temporarily neutralise GNOME shortcuts and restore them afterwards.

    Originals are persisted so a crashed installer can be recovered on the
    next login instead of leaving the desktop permanently locked.
    """

    def __init__(self):
        self._original: list[tuple[str, str, str]] = []
        self._locked = False
        self._file = config_home / "myelin" / "session-lockdown.json"

    @staticmethod
    def _pid_alive(pid: int) -> bool:
        if pid <= 0:
            return False
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        except PermissionError:
            return True
        except OSError:
            return False
        return True

    def restore_stale(self) -> None:
        try:
            data = json.loads(self._file.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return
        if not isinstance(data, dict) or self._pid_alive(int(data.get("pid", 0))):
            return
        for schema, key, value in data.get("keys", []):
            gset(schema, key, value)
        try:
            self._file.unlink()
        except OSError:
            pass

    def start(self) -> None:
        if self._locked or not session_lockdown_supported():
            return
        self.restore_stale()
        original = []
        for schema, key, locked in LOCKDOWN_KEYS:
            current = gget(schema, key)
            if current is None:
                continue
            original.append((schema, key, current))
            gset(schema, key, locked)
        self._original = original
        self._locked = True
        try:
            self._file.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            self._file.write_text(
                json.dumps({"pid": os.getpid(), "keys": original}),
                encoding="utf-8",
            )
        except OSError:
            pass

    def restore(self) -> None:
        if not self._locked:
            return
        for schema, key, value in self._original:
            gset(schema, key, value)
        self._original = []
        self._locked = False
        try:
            self._file.unlink()
        except OSError:
            pass


def backend_path() -> Path:
    """Locate the installation backend, installed or beside this script."""
    installed = Path("/usr/libexec/myelin-install-backend.sh")
    if installed.is_file():
        return installed
    return Path(__file__).with_name("install-backend.sh")


def icon_asset_dir() -> Path:
    installed = Path("/usr/share/myelin/installer/icons")
    if installed.is_dir():
        return installed
    return Path(__file__).with_name("icons")


def register_icons() -> None:
    """Make the installer's own SVG icon set available to GTK."""
    display = Gdk.Display.get_default()
    if display is None:
        return
    directory = icon_asset_dir()
    if directory.is_dir():
        Gtk.IconTheme.get_for_display(display).add_search_path(str(directory))


def media_root() -> str:
    return os.environ.get("MYELIN_MEDIA", "/run/media")


def backend_command(plan: "ApplyPlan") -> list[str]:
    """Command that installs the system; pkexec only when not already root."""
    runner = ["/usr/bin/pkexec"] if os.geteuid() != 0 and Path("/usr/bin/pkexec").exists() else []
    command = runner + [
        "/bin/sh",
        str(backend_path()),
        "--disk",
        plan.disk,
        "--media",
        media_root(),
        "--username",
        plan.username,
        "--hostname",
        plan.nickname or "myelinos",
        "--fs",
        plan.root_fs,
        "--timezone",
        plan.timezone,
        "--locale",
        plan.locale,
        "--shell",
        plan.shell,
        "--tier",
        plan.tier,
        "--desktop-json",
        "/run/myelin-installer-choices.json",
    ]
    if plan.snapshots:
        command.append("--timeshift")
    else:
        command.append("--no-timeshift")
    if plan.online:
        if plan.pkg_pairs:
            command += ["--pkg-list", "/run/myelin-installer-packages.txt"]
    else:
        command.append("--offline")
    if plan.root_part:
        command += ["--root-part", plan.root_part]
        command += ["--format-root", "1" if plan.format_root else "0"]
    if plan.esp_part:
        command += ["--esp-part", plan.esp_part]
    if plan.home_part:
        command += ["--home-part", plan.home_part]
    return command


@dataclass
class ApplyPlan:
    nickname: str = ""
    disk: str = ""
    root_fs: str = "btrfs"
    root_part: str = ""
    esp_part: str = ""
    home_part: str = ""
    format_root: bool = True
    timezone: str = "UTC"
    locale: str = "en_US.UTF-8"
    username: str = ""
    user_password: str = ""
    root_password: str = ""
    bundles: list[str] = field(default_factory=list)
    pkg_pairs: list[tuple[str, str]] = field(default_factory=list)
    online: bool = False
    scheme: str = "prefer-dark"
    accent: str = "blue"
    win_layout: str = ":minimize,maximize,close"
    scale: str = "1.0"
    clock: str = "24h"
    night_light: bool = False
    hot_corners: bool = True
    telemetry_off: bool = True
    location_off: bool = True
    snapshots: bool = True
    launch_security: bool = True
    git_name: str = ""
    git_email: str = ""
    power: str = "balanced"
    tier: str = "standard"
    flatpak: bool = True
    ssh_agent: bool = True
    shell: str = "/bin/bash"
    input_layout: str = "us"


def desktop_choices(plan: ApplyPlan) -> dict:
    """Desktop preferences stored for the installed system's first boot."""
    return {
        "color-scheme": plan.scheme,
        "accent-color": plan.accent,
        "text-scaling-factor": plan.scale,
        "clock-format": plan.clock,
        "button-layout": plan.win_layout,
        "night-light": plan.night_light,
        "hot-corners": plan.hot_corners,
        "telemetry-off": plan.telemetry_off,
        "location-off": plan.location_off,
        "daily-snapshots": plan.snapshots,
        "git-user-name": plan.git_name,
        "git-user-email": plan.git_email,
        "power-profile": plan.power,
        "domain-tier": plan.tier,
        "flathub": plan.flatpak,
        "ssh-agent": plan.ssh_agent,
        "shell": plan.shell,
        "input-layout": plan.input_layout,
        "launch-security-center": plan.launch_security,
    }


# ---------------------------------------------------------------------------
# Widgets
# ---------------------------------------------------------------------------


class CanvasBackdrop(Gtk.Box):
    """Pure solid dark backdrop."""

    def __init__(self):
        super().__init__()
        self.add_css_class("myelin-canvas-base")
        self.set_hexpand(True)
        self.set_vexpand(True)


class GlassCard(Gtk.Box):
    def __init__(self, spacing: int = 12, interactive: bool = False):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=spacing)
        self.add_css_class("myelin-card")
        if interactive:
            self.add_css_class("myelin-card-interactive")

    def set_selected(self, selected: bool) -> None:
        if selected:
            self.add_css_class("myelin-card-selected")
        else:
            self.remove_css_class("myelin-card-selected")


class IconTile(Gtk.Box):
    def __init__(self, icon_name: str, size: int = 36, icon_size: int = 16):
        super().__init__()
        self.add_css_class("myelin-icon-tile")
        self.set_size_request(size, size)
        self.set_hexpand(False)
        self.set_vexpand(False)
        self.set_halign(Gtk.Align.CENTER)
        self.set_valign(Gtk.Align.CENTER)
        image = themed_icon(icon_name)
        image.set_pixel_size(icon_size)
        image.set_halign(Gtk.Align.CENTER)
        image.set_valign(Gtk.Align.CENTER)
        image.set_hexpand(True)
        image.set_vexpand(True)
        self.append(image)


class Stepper(Gtk.Box):
    """Navigable vertical step list displayed in the left-hand pane."""

    def __init__(self, steps: list[Step], on_select=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self.add_css_class("myelin-stepper")
        self._on_select = on_select
        self._rows: list[Gtk.Button] = []
        self._badges: list[Gtk.Label] = []
        self._titles: list[Gtk.Label] = []
        for index, step in enumerate(steps):
            btn = Gtk.Button()
            btn.add_css_class("myelin-step-row")
            btn.set_has_frame(False)
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            badge = Gtk.Label(label=str(index + 1))
            badge.add_css_class("myelin-step-badge")
            badge.set_halign(Gtk.Align.CENTER)
            badge.set_valign(Gtk.Align.CENTER)
            text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1, hexpand=True)
            title = Gtk.Label(label=step.title, xalign=0)
            title.add_css_class("myelin-step-title")
            sub = Gtk.Label(label=step.subtitle, xalign=0, wrap=True)
            sub.add_css_class("myelin-step-sub")
            text.append(title)
            text.append(sub)
            row.append(badge)
            row.append(text)
            btn.set_child(row)
            btn.connect("clicked", self._handle_click, index)
            self.append(btn)
            self._rows.append(btn)
            self._badges.append(badge)
            self._titles.append(title)
        self.set_current(0)

    def _handle_click(self, _btn, index: int) -> None:
        if self._on_select is not None:
            self._on_select(index)

    def set_current(self, index: int) -> None:
        for i, row in enumerate(self._rows):
            badge = self._badges[i]
            title = self._titles[i]
            row.remove_css_class("myelin-step-row-active")
            row.remove_css_class("myelin-step-row-done")
            badge.remove_css_class("myelin-step-badge-active")
            badge.remove_css_class("myelin-step-badge-done")
            title.remove_css_class("myelin-step-title-active")
            title.remove_css_class("myelin-step-title-done")
            if i < index:
                badge.set_text("✓")
                row.add_css_class("myelin-step-row-done")
                badge.add_css_class("myelin-step-badge-done")
                title.add_css_class("myelin-step-title-done")
            elif i == index:
                badge.set_text(str(i + 1))
                row.add_css_class("myelin-step-row-active")
                badge.add_css_class("myelin-step-badge-active")
                title.add_css_class("myelin-step-title-active")
            else:
                badge.set_text(str(i + 1))


class FloatingEntry(Gtk.Box):
    """Input field with a clean static label above the entry (no overlap)."""

    def __init__(
        self,
        label: str,
        placeholder: str = "",
        validator=None,
        initial: str = "",
        help_text: str = "",
        strip: bool = True,
    ):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        self._validator = validator
        self._help_default = help_text
        self._placeholder = placeholder
        self._strip = strip
        self._touched = False
        self._timeout = 0
        self._valid = True

        self.float_label = Gtk.Label(label=label, xalign=0)
        self.float_label.add_css_class("myelin-float-label")
        self.append(self.float_label)

        self.entry = Gtk.Entry()
        self.entry.set_placeholder_text(placeholder)
        self.entry.set_text(initial)
        self.append(self.entry)

        self.help = Gtk.Label(label=help_text, xalign=0, wrap=True)
        self.help.add_css_class("myelin-field-help")
        self.help.set_visible(bool(help_text))
        self.append(self.help)

        self.entry.connect("changed", self._on_changed)
        focus = Gtk.EventControllerFocus()
        focus.connect("leave", self._on_focus_leave)
        self.entry.add_controller(focus)
        if initial:
            self._validate(show=False)

    def _on_changed(self, _entry) -> None:
        if self._timeout:
            GLib.source_remove(self._timeout)
        self._timeout = GLib.timeout_add(300, self._debounced)

    def _debounced(self) -> bool:
        self._timeout = 0
        self._validate(show=self._touched or bool(self.entry.get_text()))
        return GLib.SOURCE_REMOVE

    def _on_focus_leave(self, _controller) -> None:
        self._touched = True
        self._validate(show=True)

    def _validate(self, show: bool = True) -> bool:
        raw = self.entry.get_text()
        value = raw.strip() if self._strip else raw
        ok, message = True, self._help_default
        if self._validator is not None:
            ok, message = self._validator(value)
        self._valid = ok
        if not show:
            return ok
        self.entry.remove_css_class("myelin-input-error")
        self.help.remove_css_class("myelin-field-error")
        self.help.remove_css_class("myelin-field-ok")
        if not ok:
            self.entry.add_css_class("myelin-input-error")
            self.help.add_css_class("myelin-field-error")
            self.help.set_text(message)
            self.help.set_visible(True)
        else:
            if value:
                self.help.add_css_class("myelin-field-ok")
            self.help.set_text(message if value else self._help_default)
            self.help.set_visible(bool(message))
        return ok

    def is_valid(self) -> bool:
        return self._validate(show=False)

    def show_validation(self) -> bool:
        self._touched = True
        return self._validate(show=True)

    def get_text(self) -> str:
        raw = self.entry.get_text()
        return raw.strip() if self._strip else raw


class SegmentedControl(Gtk.Box):
    def __init__(self, options: list[tuple[str, str]], on_changed=None):
        super().__init__(orientation=Gtk.Orientation.HORIZONTAL, spacing=2)
        self.add_css_class("myelin-segmented")
        self._on_changed = on_changed
        self._buttons: list[tuple[str, Gtk.ToggleButton]] = []
        group = None
        for value, label in options:
            button = Gtk.ToggleButton(label=label)
            button.add_css_class("myelin-seg-btn")
            if group is None:
                group = button
            else:
                button.set_group(group)
            button.connect("toggled", self._on_toggled)
            self.append(button)
            self._buttons.append((value, button))
        if self._buttons:
            self._buttons[0][1].set_active(True)
        self._sync()

    def _on_toggled(self, button: Gtk.ToggleButton) -> None:
        self._sync()
        if button.get_active() and self._on_changed is not None:
            self._on_changed(self.get_selected())

    def _sync(self) -> None:
        for _value, button in self._buttons:
            if button.get_active():
                button.add_css_class("myelin-seg-btn-selected")
            else:
                button.remove_css_class("myelin-seg-btn-selected")

    def get_selected(self):
        for value, button in self._buttons:
            if button.get_active():
                return value
        return self._buttons[0][0] if self._buttons else None

    def set_selected(self, value) -> None:
        for item_value, button in self._buttons:
            if item_value == value:
                button.set_active(True)
                return


class ChoiceCard(Gtk.ToggleButton):
    def __init__(
        self,
        value: str,
        title: str,
        body: str = "",
        icon_name: str | None = None,
        badge: str | None = None,
    ):
        super().__init__()
        self.value = value
        self.add_css_class("myelin-choice")
        content = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        if icon_name:
            content.append(IconTile(icon_name, 36, 16))
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3, hexpand=True)
        title_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        title_label = Gtk.Label(label=title, xalign=0, hexpand=True)
        title_label.add_css_class("myelin-choice-title")
        title_row.append(title_label)
        if badge:
            badge_label = Gtk.Label(label=badge)
            badge_label.add_css_class("myelin-badge")
            badge_label.set_valign(Gtk.Align.CENTER)
            title_row.append(badge_label)
        text.append(title_row)
        if body:
            body_label = Gtk.Label(label=body, xalign=0, wrap=True)
            body_label.add_css_class("myelin-muted")
            text.append(body_label)
        content.append(text)
        check = Gtk.Image.new_from_icon_name("object-select-symbolic")
        check.add_css_class("myelin-choice-check")
        check.set_valign(Gtk.Align.CENTER)
        content.append(check)
        self.set_child(content)
        self.connect("toggled", self._on_toggled)

    def _on_toggled(self, button: Gtk.ToggleButton) -> None:
        if button.get_active():
            button.add_css_class("myelin-choice-selected")
        else:
            button.remove_css_class("myelin-choice-selected")


class ColorDot(Gtk.Box):
    def __init__(self, name: str, size: int = 18):
        super().__init__()
        self.add_css_class("myelin-dot")
        self.add_css_class(f"myelin-dot-{name}")
        self.set_size_request(size, size)
        self.set_halign(Gtk.Align.CENTER)
        self.set_valign(Gtk.Align.CENTER)


class AccentSwatch(Gtk.ToggleButton):
    def __init__(self, name: str):
        super().__init__()
        self.name = name
        self.add_css_class("myelin-swatch")
        self.set_tooltip_text(name.replace("-", " ").title())
        self.set_child(ColorDot(name, 18))
        self.connect("toggled", self._on_toggled)

    def _on_toggled(self, button: Gtk.ToggleButton) -> None:
        if button.get_active():
            button.add_css_class("myelin-swatch-selected")
        else:
            button.remove_css_class("myelin-swatch-selected")


class SwitchRow(Gtk.Box):
    def __init__(self, title: str, description: str = "", active: bool = False, on_changed=None):
        super().__init__(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
        self.add_css_class("myelin-switch-row")
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, hexpand=True)
        title_label = Gtk.Label(label=title, xalign=0)
        title_label.add_css_class("myelin-switch-title")
        text.append(title_label)
        if description:
            desc = Gtk.Label(label=description, xalign=0, wrap=True)
            desc.add_css_class("myelin-muted")
            text.append(desc)
        self.append(text)
        self.switch = Gtk.Switch(active=active)
        self.switch.set_valign(Gtk.Align.CENTER)
        if on_changed is not None:
            self.switch.connect("state-set", lambda _sw, state: (on_changed(state), False)[1])
        self.append(self.switch)

    def get_active(self) -> bool:
        return self.switch.get_active()

    def set_active(self, active: bool) -> None:
        self.switch.set_active(active)


class GradientProgress(Gtk.Overlay):
    """Progress bar with a gradient fill and an opacity-only sheen."""

    def __init__(self, height: int = 14, shimmer: bool = True, thin: bool = False):
        super().__init__()
        self._fraction = 0.0
        self._target = 0.0
        self._timeout = 0
        self.set_hexpand(True)
        self.set_size_request(-1, height)
        self.bar = Gtk.ProgressBar()
        self.bar.add_css_class("myelin-progress")
        if thin or height <= 8:
            self.bar.add_css_class("myelin-progress-thin")
        self.bar.set_valign(Gtk.Align.CENTER)
        self.bar.set_show_text(False)
        self.set_child(self.bar)

    def set_fraction(self, value: float) -> None:
        self._target = max(0.0, min(1.0, value))
        if self._timeout == 0:
            self._timeout = GLib.timeout_add(50, self._tick)

    def stop(self) -> None:
        if self._timeout:
            GLib.source_remove(self._timeout)
            self._timeout = 0

    def _tick(self) -> bool:
        delta = self._target - self._fraction
        if abs(delta) < 0.004:
            self._fraction = self._target
            self.bar.set_fraction(self._fraction)
            self._timeout = 0
            return GLib.SOURCE_REMOVE
        self._fraction += delta * 0.25
        self.bar.set_fraction(self._fraction)
        return GLib.SOURCE_CONTINUE


class ProgressPanel(GlassCard):
    def __init__(self):
        super().__init__(spacing=12)
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.phase = Gtk.Label(label="Preparing...", xalign=0, hexpand=True)
        self.phase.add_css_class("myelin-progress-phase")
        self.percent = Gtk.Label(label="0%")
        self.percent.add_css_class("myelin-progress-percent")
        tabular(self.percent)
        header.append(self.phase)
        header.append(self.percent)
        self.append(header)

        self.bar = GradientProgress(14, shimmer=True)
        self.append(self.bar)

        meta = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.eta = Gtk.Label(label="Estimating...", xalign=0, hexpand=True)
        self.eta.add_css_class("myelin-muted")
        tabular(self.eta)
        self.counter = Gtk.Label(label="")
        self.counter.add_css_class("myelin-muted")
        tabular(self.counter)
        meta.append(self.eta)
        meta.append(self.counter)
        self.append(meta)

        self.dl_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self.download = Gtk.Label(label="", xalign=0, wrap=True, hexpand=True)
        self.download.add_css_class("myelin-muted")
        self.dl_eta = Gtk.Label(label="")
        self.dl_eta.add_css_class("myelin-muted")
        tabular(self.dl_eta)
        self.dl_percent = Gtk.Label(label="")
        self.dl_percent.add_css_class("myelin-dl-percent")
        tabular(self.dl_percent)
        self.dl_row.append(self.download)
        self.dl_row.append(self.dl_eta)
        self.dl_row.append(self.dl_percent)
        self.dl_row.set_visible(False)
        self.append(self.dl_row)
        self.dl_bar = GradientProgress(6, shimmer=True)
        self.dl_bar.set_visible(False)
        self.append(self.dl_bar)

        self.auth_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.spinner = Gtk.Spinner()
        self.auth_label = Gtk.Label(label="Waiting for administrator authorization...", xalign=0)
        self.auth_label.add_css_class("myelin-muted")
        self.auth_row.append(self.spinner)
        self.auth_row.append(self.auth_label)
        self.auth_row.set_visible(False)
        self.append(self.auth_row)
        self._started = time.monotonic()

    def start(self) -> None:
        self._started = time.monotonic()

    def set_progress(self, fraction: float, phase: str | None = None, counter: str | None = None) -> None:
        fraction = max(0.0, min(1.0, fraction))
        self.bar.set_fraction(fraction)
        self.percent.set_text(f"{int(round(fraction * 100))}%")
        if phase:
            self.phase.set_text(phase)
        if counter is not None:
            self.counter.set_text(counter)
        elapsed = max(0.0, time.monotonic() - self._started)
        if fraction >= 1:
            self.eta.set_text("Complete")
        elif fraction > 0.05 and elapsed > 2:
            self.eta.set_text(format_eta(elapsed * (1 - fraction) / fraction))
        else:
            self.eta.set_text("Estimating...")

    def set_download(self, fraction: float, text: str, eta: str = "") -> None:
        self.dl_row.set_visible(True)
        self.dl_bar.set_visible(True)
        self.dl_bar.set_fraction(fraction)
        self.download.set_text(text)
        self.dl_percent.set_text(f"{int(round(fraction * 100))}%")
        self.dl_eta.set_text(eta)

    def set_auth_waiting(self, waiting: bool) -> None:
        self.auth_row.set_visible(waiting)
        if waiting:
            self.spinner.start()
        else:
            self.spinner.stop()

    def finish(self, ok: bool = True) -> None:
        self.phase.set_text("Installation complete" if ok else "Completed with warnings")
        self.percent.set_text("100%")
        self.eta.set_text("Complete")
        self.bar.set_fraction(1.0)
        self.dl_bar.set_fraction(1.0)
        self.set_auth_waiting(False)


class LogDrawer(Gtk.Box):
    def __init__(self):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        self._warnings = 0
        self._open = False

        self.toggle = Gtk.Button()
        self.toggle.add_css_class("myelin-btn-ghost")
        self.toggle.connect("clicked", self._on_toggle)
        toggle_content = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        toggle_content.append(Gtk.Image.new_from_icon_name("utilities-terminal-symbolic"))
        self.toggle_label = Gtk.Label(label="View installation log")
        toggle_content.append(self.toggle_label)
        self.warn_badge = Gtk.Label(label="0")
        self.warn_badge.add_css_class("myelin-log-badge")
        self.warn_badge.set_visible(False)
        toggle_content.append(self.warn_badge)
        self.chevron = Gtk.Image.new_from_icon_name("pan-down-symbolic")
        toggle_content.append(self.chevron)
        self.toggle.set_child(toggle_content)
        self.append(self.toggle)

        self.revealer = Gtk.Revealer()
        self.revealer.set_transition_type(Gtk.RevealerTransitionType.SLIDE_DOWN)
        self.revealer.set_transition_duration(250)
        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        panel.add_css_class("myelin-log")

        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        title = Gtk.Label(label="INSTALLATION LOG", xalign=0, hexpand=True)
        title.add_css_class("myelin-log-title")
        header.append(title)
        self.status = Gtk.Label(label="")
        self.status.add_css_class("myelin-log-status")
        header.append(self.status)
        copy_btn = Gtk.Button(label="Copy")
        copy_btn.add_css_class("myelin-btn-ghost")
        copy_btn.connect("clicked", self._on_copy)
        header.append(copy_btn)
        save_btn = Gtk.Button(label="Save")
        save_btn.add_css_class("myelin-btn-ghost")
        save_btn.connect("clicked", self._on_save)
        header.append(save_btn)
        panel.append(header)

        self.scroll = Gtk.ScrolledWindow()
        self.scroll.set_policy(Gtk.PolicyType.AUTOMATIC, Gtk.PolicyType.AUTOMATIC)
        self.scroll.set_min_content_height(180)
        self.scroll.set_vexpand(True)
        self.view = Gtk.TextView()
        self.view.set_editable(False)
        self.view.set_monospace(True)
        self.view.set_wrap_mode(Gtk.WrapMode.NONE)
        self.view.set_cursor_visible(False)
        self.buffer = self.view.get_buffer()
        self.tag_warn = self.buffer.create_tag("warn", foreground="#FBBF24")
        self.tag_error = self.buffer.create_tag("error", foreground="#F87171")
        self.tag_ok = self.buffer.create_tag("ok", foreground="#34D399")
        self.tag_muted = self.buffer.create_tag("muted", foreground="#94A3B8")
        self.scroll.set_child(self.view)
        panel.append(self.scroll)
        self.revealer.set_child(panel)
        self.append(self.revealer)

    def _on_toggle(self, _button) -> None:
        self.set_open(not self._open)

    def set_open(self, open_: bool) -> None:
        self._open = open_
        self.revealer.set_reveal_child(open_)
        self.toggle_label.set_text("Hide installation log" if open_ else "View installation log")
        self.chevron.set_from_icon_name("pan-up-symbolic" if open_ else "pan-down-symbolic")

    def is_open(self) -> bool:
        return self._open

    def append_log(self, text: str, level: str = "info") -> None:
        tag = {
            "warn": self.tag_warn,
            "error": self.tag_error,
            "ok": self.tag_ok,
            "muted": self.tag_muted,
        }.get(level)
        prefix = {"warn": "[warn] ", "error": "[error] ", "ok": "[ok] "}.get(level, "")
        end = self.buffer.get_end_iter()
        payload = prefix + text + "\n"
        if tag is not None:
            self.buffer.insert_with_tags(end, payload, tag)
        else:
            self.buffer.insert(end, payload)
        if self.buffer.get_line_count() > 2000:
            start = self.buffer.get_start_iter()
            cut = start.copy()
            cut.forward_lines(500)
            self.buffer.delete(start, cut)
        adjustment = self.scroll.get_vadjustment()
        if adjustment.get_value() + adjustment.get_page_size() >= adjustment.get_upper() - 30:
            GLib.idle_add(self._scroll_to_end)

    def _scroll_to_end(self) -> bool:
        adjustment = self.scroll.get_vadjustment()
        adjustment.set_value(max(0.0, adjustment.get_upper() - adjustment.get_page_size()))
        return GLib.SOURCE_REMOVE

    def clear(self) -> None:
        self.buffer.set_text("")
        self._warnings = 0
        self.warn_badge.set_visible(False)

    def bump_warning(self) -> None:
        self._warnings += 1
        self.warn_badge.set_text(str(self._warnings))
        self.warn_badge.set_visible(True)

    def plain_text(self) -> str:
        return self.buffer.get_text(self.buffer.get_start_iter(), self.buffer.get_end_iter(), False)

    def _on_copy(self, _button) -> None:
        try:
            display = Gdk.Display.get_default()
            if display is None:
                raise RuntimeError("no display")
            clipboard = display.get_clipboard()
            text = self.plain_text()
            if hasattr(clipboard, "set_text"):
                clipboard.set_text(text)
            else:
                clipboard.set(text)
            self.status.set_text("Copied")
        except Exception:
            self.status.set_text("Copy failed")

    def _on_save(self, _button) -> None:
        target = Path.home() / "myelin-installer.log"
        try:
            target.write_text(self.plain_text(), encoding="utf-8")
            self.status.set_text(f"Saved {target.name}")
        except OSError:
            self.status.set_text("Save failed")


class FeatureCarousel(GlassCard):
    def __init__(self, tips: list[tuple[str, str, str]]):
        super().__init__(spacing=10)
        self._tips = tips
        self._index = 0
        self._timeout = 0
        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self.stack.set_transition_duration(450)
        for index, (icon, title, body) in enumerate(tips):
            page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            row.append(IconTile(icon, 36, 16))
            title_label = Gtk.Label(label=title, xalign=0, hexpand=True)
            title_label.add_css_class("myelin-tip-title")
            row.append(title_label)
            page.append(row)
            body_label = Gtk.Label(label=body, xalign=0, wrap=True)
            body_label.add_css_class("myelin-muted")
            page.append(body_label)
            self.stack.add_named(page, f"tip{index}")
        self.append(self.stack)

        dots = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=5)
        dots.set_halign(Gtk.Align.CENTER)
        self._dots: list[Gtk.Box] = []
        for _tip in tips:
            dot = Gtk.Box()
            dot.add_css_class("myelin-tip-dot")
            dots.append(dot)
            self._dots.append(dot)
        self.append(dots)
        self._update_dots()

    def _update_dots(self) -> None:
        for index, dot in enumerate(self._dots):
            if index == self._index:
                dot.add_css_class("myelin-tip-dot-active")
            else:
                dot.remove_css_class("myelin-tip-dot-active")

    def start(self) -> None:
        if not animations_enabled() or self._timeout:
            return
        self._timeout = GLib.timeout_add_seconds(6, self._advance)

    def stop(self) -> None:
        if self._timeout:
            GLib.source_remove(self._timeout)
            self._timeout = 0

    def _advance(self) -> bool:
        self._index = (self._index + 1) % len(self._tips)
        self.stack.set_visible_child_name(f"tip{self._index}")
        self._update_dots()
        return GLib.SOURCE_CONTINUE


class CompletionBadge(Gtk.Box):
    def __init__(self):
        super().__init__()
        self.add_css_class("myelin-completion")
        self.set_halign(Gtk.Align.CENTER)
        self.set_valign(Gtk.Align.CENTER)
        self.set_size_request(84, 84)
        self.check = Gtk.Image.new_from_icon_name("object-select-symbolic")
        self.check.set_pixel_size(34)
        self.check.add_css_class("myelin-completion-check")
        self.check.set_halign(Gtk.Align.CENTER)
        self.check.set_valign(Gtk.Align.CENTER)
        self.check.set_hexpand(True)
        self.check.set_vexpand(True)
        self.append(self.check)

    def play(self) -> None:
        if animations_enabled():
            self.check.remove_css_class("myelin-completion-pop")
            self.check.add_css_class("myelin-completion-pop")


class ProfileCard(GlassCard):
    def __init__(self, profile: dict, on_group, on_sub):
        super().__init__(spacing=10)
        self.profile = profile
        self._expanded = False

        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        header.append(IconTile(profile["icon"], 36, 16))
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, hexpand=True)
        title = Gtk.Label(label=profile["title"], xalign=0)
        title.add_css_class("myelin-section-title")
        subtitle = Gtk.Label(label=profile["subtitle"], xalign=0, wrap=True)
        subtitle.add_css_class("myelin-muted")
        text.append(title)
        text.append(subtitle)
        header.append(text)

        self.group_cb = Gtk.CheckButton()
        self.group_cb.set_valign(Gtk.Align.CENTER)
        self.group_cb.set_tooltip_text("Select the entire profile")
        self.group_cb.connect("toggled", on_group, profile["id"])
        header.append(self.group_cb)

        self.expand_btn = Gtk.Button()
        self.expand_btn.add_css_class("myelin-icon-btn")
        self.expand_icon = Gtk.Image.new_from_icon_name("pan-down-symbolic")
        self.expand_btn.set_child(self.expand_icon)
        self.expand_btn.set_tooltip_text("Show sub-profiles")
        self.expand_btn.connect("clicked", self._toggle_expand)
        header.append(self.expand_btn)
        self.append(header)

        self.revealer = Gtk.Revealer()
        self.revealer.set_transition_type(Gtk.RevealerTransitionType.SLIDE_DOWN)
        self.revealer.set_transition_duration(220)
        sub_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        sub_box.set_margin_top(4)
        self.sub_checks: list[tuple[str, list[str], Gtk.CheckButton]] = []
        for sub_name, sub_desc, pkgs in profile["subprofiles"]:
            row = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
            cb = Gtk.CheckButton(label=sub_name)
            cb.set_margin_start(4)
            cb.connect("toggled", on_sub, profile["id"])
            row.append(cb)
            desc = Gtk.Label(label=sub_desc, xalign=0, wrap=True)
            desc.add_css_class("myelin-muted")
            desc.set_margin_start(28)
            row.append(desc)
            chips = Gtk.Label(label=", ".join(pkgs), xalign=0, wrap=True)
            chips.add_css_class("myelin-muted")
            chips.set_margin_start(28)
            row.append(chips)
            sub_box.append(row)
            self.sub_checks.append((sub_name, pkgs, cb))
        self.revealer.set_child(sub_box)
        self.append(self.revealer)

    def _toggle_expand(self, _button) -> None:
        self._expanded = not self._expanded
        self.revealer.set_reveal_child(self._expanded)
        self.expand_icon.set_from_icon_name("pan-up-symbolic" if self._expanded else "pan-down-symbolic")


# ---------------------------------------------------------------------------
# Wizard window
# ---------------------------------------------------------------------------


class InstallerWindow(Gtk.ApplicationWindow):
    def __init__(self, app: Gtk.Application):
        super().__init__(application=app, title="MyelinOS Installer")
        self.set_default_size(1280, 800)
        self.set_deletable(False)
        self.fullscreen()
        self._allow_close = False
        self._syncing_checks = False
        self.installing = False
        self.install_done = False
        self.visited = {0}
        self._current_step = 0
        self._current_page = "welcome"
        self._editing_from_review = False
        self.scheme_selected = "dark"
        self.accent_selected = "blue"
        self.tier_selected = "standard"
        # Offline by default: install only what the medium already provides.
        self.online_install = False
        self.sub_checks: list[tuple[str, str, list[str], Gtk.CheckButton, Gtk.CheckButton]] = []
        self.group_map: dict[str, tuple[Gtk.CheckButton, list[Gtk.CheckButton]]] = {}
        self.review_values: dict[str, Gtk.Label] = {}
        self.connect("close-request", self._on_close_request)
        self._build_ui()
        self._select_step(0, "welcome")
        self._validate_inputs()

        # Lock the session down until the installer is completed or exited.
        self._lockdown = SessionLockdown()
        self._lockdown.start()
        self._inhibit = app.inhibit(
            self,
            Gtk.ApplicationInhibitFlags.LOGOUT
            | Gtk.ApplicationInhibitFlags.SWITCH
            | Gtk.ApplicationInhibitFlags.SUSPEND
            | Gtk.ApplicationInhibitFlags.IDLE,
            "MyelinOS installer is running",
        )

    # -- construction -----------------------------------------------------

    def _build_ui(self) -> None:
        root = Gtk.Overlay()
        root.add_css_class("myelin-root")
        root.set_child(CanvasBackdrop())

        shell = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=0)
        shell.add_css_class("myelin-shell")
        shell.set_halign(Gtk.Align.FILL)
        shell.set_valign(Gtk.Align.FILL)
        shell.set_hexpand(True)
        shell.set_vexpand(True)
        for side in ("top", "bottom", "start", "end"):
            getattr(shell, f"set_margin_{side}")(16)
        root.add_overlay(shell)
        self.set_child(root)
        self.shell = shell

        # === Left Navigation Pane: Reserved Minimal Header + Scrollable Steps + Status ===
        left_pane = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        left_pane.set_size_request(256, -1)
        left_pane.add_css_class("myelin-left-pane")

        brand_slot = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        brand_slot.add_css_class("myelin-brand-slot")
        brand_title = Gtk.Label(label="MyelinOS", xalign=0)
        brand_title.add_css_class("myelin-brand-title")
        brand_sub = Gtk.Label(label="System installer", xalign=0)
        brand_sub.add_css_class("myelin-brand-sub")
        brand_slot.append(brand_title)
        brand_slot.append(brand_sub)
        left_pane.append(brand_slot)

        pane_scroller = Gtk.ScrolledWindow()
        pane_scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        pane_scroller.set_vexpand(True)
        self.stepper = Stepper(STEPS, on_select=self._on_step_clicked)
        pane_scroller.set_child(self.stepper)
        left_pane.append(pane_scroller)

        term_btn = Gtk.Button(label="Open Terminal (Shell)")
        term_btn.add_css_class("myelin-btn-secondary")
        term_btn.set_tooltip_text("Open a live root shell to configure disks, partitions, or network manually (Shift+F10)")
        term_btn.connect("clicked", lambda _b: self._launch_terminal())
        left_pane.append(term_btn)

        status_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.step_pill = Gtk.Label(label=f"Step 1 of {len(STEPS)}", xalign=0, hexpand=True)
        self.step_pill.add_css_class("myelin-stage-pill")
        status_box.append(self.step_pill)
        left_pane.append(status_box)
        shell.append(left_pane)

        # === Right Main Area: Page Stack + Footer ===
        main_area = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0, hexpand=True, vexpand=True)
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        content.add_css_class("myelin-content")
        content.set_vexpand(True)
        content.set_hexpand(True)
        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.SLIDE_LEFT_RIGHT)
        self.stack.set_transition_duration(250)
        self.stack.set_vexpand(True)
        self.stack.set_hexpand(True)
        self.stack.add_named(self._build_welcome_page(), "welcome")
        self.stack.add_named(self._build_storage_page(), "storage")
        self.stack.add_named(self._build_account_page(), "account")
        self.stack.add_named(self._build_appearance_page(), "appearance")
        self.stack.add_named(self._build_security_page(), "security")
        self.stack.add_named(self._build_profiles_page(), "profiles")
        self.stack.add_named(self._build_review_page(), "review")
        self.stack.add_named(self._build_installing_page(), "installing")
        self.stack.add_named(self._build_ready_page(), "ready")
        content.append(self.stack)
        main_area.append(content)

        footer = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        footer.add_css_class("myelin-footer")
        self.footer_status = Gtk.Label(label="")
        self.footer_status.add_css_class("myelin-muted")
        self.footer_status.set_valign(Gtk.Align.CENTER)
        footer.append(self.footer_status)
        footer.append(Gtk.Box(hexpand=True))
        self.back_btn = Gtk.Button(label="Back")
        self.back_btn.add_css_class("myelin-btn-secondary")
        self.back_btn.connect("clicked", self.on_back)
        footer.append(self.back_btn)
        self.next_btn = Gtk.Button(label="Continue")
        self.next_btn.add_css_class("myelin-btn-primary")
        self.next_btn.connect("clicked", self.on_next)
        footer.append(self.next_btn)
        main_area.append(footer)
        shell.append(main_area)

        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self._on_key_pressed)
        self.add_controller(keys)

    def _page_scaffold(
        self, title: str, subtitle: str, icon: str | None = None
    ) -> tuple[Gtk.ScrolledWindow, Gtk.Box]:
        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        scroller.set_vexpand(True)
        scroller.set_hexpand(True)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        box.add_css_class("myelin-page")
        icon = icon or PAGE_ICONS.get(title)
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        if icon:
            header.append(IconTile(icon, 44, 20))
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, hexpand=True)
        title_label = Gtk.Label(label=title, xalign=0, wrap=True)
        title_label.add_css_class("myelin-page-title")
        sub_label = Gtk.Label(label=subtitle, xalign=0, wrap=True)
        sub_label.add_css_class("myelin-page-sub")
        text.append(title_label)
        text.append(sub_label)
        header.append(text)
        box.append(header)
        scroller.set_child(box)
        return scroller, box

    def _section(self, title: str, subtitle: str = "") -> GlassCard:
        card = GlassCard(spacing=8)
        card.add_css_class("myelin-section-card")
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        header.set_valign(Gtk.Align.CENTER)
        icon_name = SECTION_ICONS.get(title)
        if icon_name:
            icon = themed_icon(icon_name)
            icon.set_pixel_size(15)
            icon.set_halign(Gtk.Align.CENTER)
            icon.set_valign(Gtk.Align.CENTER)
            header.append(icon)
        title_label = Gtk.Label(label=title.upper(), xalign=0)
        title_label.set_valign(Gtk.Align.CENTER)
        title_label.add_css_class("myelin-section-label")
        header.append(title_label)
        card.append(header)
        if subtitle:
            sub = Gtk.Label(label=subtitle, xalign=0, wrap=True)
            sub.add_css_class("myelin-muted")
            card.append(sub)
        return card

    def _labeled_control(self, label: str, widget: Gtk.Widget) -> Gtk.Box:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        text = Gtk.Label(label=label, xalign=0)
        text.add_css_class("myelin-muted")
        box.append(text)
        box.append(widget)
        return box

    # -- pages ------------------------------------------------------------

    def _build_welcome_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Welcome to MyelinOS",
            "Let's get your new system ready. You can change almost anything here later.",
        )

        hero = GlassCard(spacing=6)
        hero_title = Gtk.Label(label="A calmer, focused Linux desktop", xalign=0, wrap=True)
        hero_title.add_css_class("myelin-section-title")
        hero_sub = Gtk.Label(
            label="We'll walk you through choosing a drive, creating your account, and picking your favorite tools.",
            xalign=0,
            wrap=True,
        )
        hero_sub.add_css_class("myelin-muted")
        hero.append(hero_title)
        hero.append(hero_sub)
        box.append(hero)

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=14, row_spacing=12)

        left_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, hexpand=True)
        identity = self._section("Name this computer", "Shown on your local network and in system settings.")
        self.nick_entry = FloatingEntry(
            "Computer name",
            placeholder="e.g. alex-laptop",
            validator=validate_nickname,
            help_text="Optional. Letters, numbers, dots, or hyphens.",
        )
        identity.append(self.nick_entry)
        left_col.append(identity)

        privacy = GlassCard(spacing=8)
        privacy_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        privacy_row.append(IconTile("security-high-symbolic", 32, 15))
        privacy_text = Gtk.Label(
            label="Private by default: telemetry and location services stay off unless you turn them on.",
            xalign=0,
            wrap=True,
            hexpand=True,
        )
        privacy_text.add_css_class("myelin-muted")
        privacy_row.append(privacy_text)
        privacy.append(privacy_row)
        left_col.append(privacy)
        cols.attach(left_col, 0, 0, 1, 1)

        storage = read_storage_info()
        mem_total, mem_avail = _read_proc_meminfo()
        is_live = storage.filesystem.lower() in {"", "rootfs", "tmpfs", "ramfs", "initramfs"}
        if is_live:
            media_root = getattr(self, "media_root", os.environ.get("MYELIN_MEDIA", "/run/media"))
            disks = list_target_disks(media_root)
            if len(disks) == 1:
                storage_value = f"{human_bytes(disks[0].size)} ({disks[0].path})"
            elif disks:
                storage_value = f"{human_bytes(sum(d.size for d in disks))} ({len(disks)} drives)"
            else:
                storage_value = "No target drives detected"
        else:
            storage_value = (
                f"{human_bytes(storage.free)} free of {human_bytes(storage.total)}"
                if storage.total
                else "Unavailable"
            )
        memory_value = (
            f"{human_bytes(mem_avail)} free of {human_bytes(mem_total)}"
            if mem_total
            else "Unavailable"
        )
        overview = self._section("About this machine")
        grid = Gtk.Grid(column_spacing=12, row_spacing=8)
        rows = [
            ("computer-symbolic", "Host", detect_host_label()),
            ("application-x-executable-symbolic", "Kernel", platform.release() or "unknown"),
            ("drive-harddisk-symbolic", "Storage", storage_value),
            ("media-memory-symbolic", "Memory", memory_value),
            ("security-high-symbolic", "Recovery", "Btrfs snapshots ready" if storage.btrfs else "Standard filesystem"),
        ]
        for r_idx, (icon_name, label, value) in enumerate(rows):
            tile = IconTile(icon_name, 32, 15)
            tile.set_halign(Gtk.Align.START)
            grid.attach(tile, 0, r_idx, 1, 1)
            name = Gtk.Label(label=label, xalign=0)
            name.add_css_class("myelin-muted")
            name.set_size_request(78, -1)
            name.set_valign(Gtk.Align.CENTER)
            grid.attach(name, 1, r_idx, 1, 1)
            value_label = Gtk.Label(label=value, xalign=0, wrap=True, hexpand=True)
            value_label.add_css_class("myelin-summary-value")
            value_label.set_valign(Gtk.Align.CENTER)
            grid.attach(value_label, 2, r_idx, 1, 1)
        overview.append(grid)
        cols.attach(overview, 1, 0, 1, 1)

        box.append(cols)
        return scroller

    def _build_appearance_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Make it feel like home",
            "Pick a theme, accent color, display scaling, and your keyboard and time zone.",
        )

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=14, row_spacing=12)

        left_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        theme = self._section("Theme & color")
        theme_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.dark_choice = ChoiceCard("dark", "Dark", "Deep slate surfaces.", "weather-clear-night-symbolic")
        self.light_choice = ChoiceCard("light", "Light", "Bright daylight look.", "weather-clear-symbolic")
        self.light_choice.set_group(self.dark_choice)
        self.dark_choice.connect("toggled", self._on_scheme_toggled)
        self.light_choice.connect("toggled", self._on_scheme_toggled)
        self.dark_choice.set_active(True)
        theme_row.append(self.dark_choice)
        theme_row.append(self.light_choice)
        theme.append(theme_row)

        accent_label = Gtk.Label(label="Accent color", xalign=0)
        accent_label.add_css_class("myelin-muted")
        theme.append(accent_label)
        accent_flow = Gtk.FlowBox()
        accent_flow.set_selection_mode(Gtk.SelectionMode.NONE)
        accent_flow.set_max_children_per_line(9)
        accent_flow.set_column_spacing(8)
        accent_flow.set_row_spacing(8)
        self.accent_buttons: list[tuple[str, AccentSwatch]] = []
        group = None
        for name, _color in ACCENTS:
            swatch = AccentSwatch(name)
            if group is None:
                group = swatch
            else:
                swatch.set_group(group)
            swatch.connect("toggled", self._on_accent_toggled, name)
            accent_flow.append(swatch)
            self.accent_buttons.append((name, swatch))
        self.accent_buttons[0][1].set_active(True)
        theme.append(accent_flow)
        left_col.append(theme)

        display = self._section("Display")
        self.scale_seg = SegmentedControl([("1.0", "100%"), ("1.15", "115%"), ("1.25", "125%")])
        display.append(self._labeled_control("Text scaling", self.scale_seg))
        self.clock_seg = SegmentedControl([("24h", "24-hour"), ("12h", "12-hour")])
        display.append(self._labeled_control("Clock format", self.clock_seg))
        self.winbtns_seg = SegmentedControl([("full", "Min + Max + Close"), ("close", "Close only")])
        display.append(self._labeled_control("Window buttons", self.winbtns_seg))
        left_col.append(display)
        cols.attach(left_col, 0, 0, 1, 1)

        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        keyboard = self._section("Keyboard")
        self.layout_dd = Gtk.DropDown.new_from_strings([label for _value, label in KEYBOARD_LAYOUTS])
        self.layout_dd.set_selected(0)
        keyboard.append(self._labeled_control("Layout", self.layout_dd))
        test_entry = FloatingEntry("Try typing here", placeholder="Test your keyboard layout...")
        keyboard.append(test_entry)
        right_col.append(keyboard)

        region = self._section("Region & time")
        self.tz_dd = Gtk.DropDown.new_from_strings(TIMEZONES)
        self.tz_dd.set_selected(0)
        region.append(self._labeled_control("Time zone", self.tz_dd))
        self.locale_dd = Gtk.DropDown.new_from_strings([label for _val, label in LOCALES])
        self.locale_dd.set_selected(0)
        region.append(self._labeled_control("Language & format", self.locale_dd))
        right_col.append(region)

        extras = self._section("Comfort")
        self.hot_corners = SwitchRow(
            "Top-left hot corner",
            "Show the window overview when moving to the top-left.",
            True,
        )
        self.night_light = SwitchRow("Night light", "Gently warm screen colors after sunset.", False)
        extras.append(self.hot_corners)
        extras.append(self.night_light)
        right_col.append(extras)
        cols.attach(right_col, 1, 0, 1, 1)

        box.append(cols)
        return scroller

    def _build_security_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Privacy & safety",
            "Choose how strictly apps are isolated and whether daily recovery snapshots are enabled.",
        )

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=14, row_spacing=12)

        tier = self._section(
            "App isolation",
            "Default boundary for supervised workloads (changeable anytime in Security Center).",
        )
        self.tier_cards: dict[str, ChoiceCard] = {}
        group = None
        tiers = [
            ("standard", "Standard", "Balanced namespaces and cgroups for everyday work.", "Recommended"),
            ("strict", "Strict", "Tight confinement for every domain; extra prompts may appear.", None),
            ("degraded", "Degraded", "Fallback mode when kernel features are unavailable.", None),
        ]
        for value, title, body, badge in tiers:
            card = ChoiceCard(value, title, body, "security-high-symbolic", badge)
            if group is None:
                group = card
            else:
                card.set_group(group)
            card.connect("toggled", self._on_tier_toggled, value)
            tier.append(card)
            self.tier_cards[value] = card
        self.tier_cards["standard"].set_active(True)
        cols.attach(tier, 0, 0, 1, 1)

        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        privacy = self._section("Privacy")
        self.telemetry_off = SwitchRow(
            "Keep telemetry & crash reports off",
            "No background usage stats or automatic error uploads.",
            True,
        )
        self.location_off = SwitchRow(
            "Keep location services off",
            "Apps must ask before accessing your location.",
            True,
        )
        self.launch_security = SwitchRow(
            "Open Security Center on first login",
            "Review domains and hardening status right away.",
            True,
        )
        privacy.append(self.telemetry_off)
        privacy.append(self.location_off)
        privacy.append(self.launch_security)
        right_col.append(privacy)

        storage = read_storage_info()
        self.storage_btrfs = storage.btrfs
        recovery = self._section("Recovery snapshots")
        drive_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        drive_row.append(IconTile("drive-harddisk-symbolic", 32, 15))
        drive_text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1, hexpand=True)
        drive_title = Gtk.Label(label=storage.device or "Live environment", xalign=0)
        drive_title.add_css_class("myelin-section-title")
        drive_meta = Gtk.Label(
            label=(
                f"{storage.filesystem or 'unknown'} - {human_bytes(storage.free)} free of {human_bytes(storage.total)}"
                if storage.total
                else "Storage info unavailable"
            ),
            xalign=0,
            wrap=True,
        )
        drive_meta.add_css_class("myelin-muted")
        drive_text.append(drive_title)
        drive_text.append(drive_meta)
        drive_row.append(drive_text)
        fs_badge = Gtk.Label(label=storage.filesystem.upper() or "OS")
        fs_badge.add_css_class("myelin-badge")
        fs_badge.set_valign(Gtk.Align.CENTER)
        drive_row.append(fs_badge)
        recovery.append(drive_row)

        usage = GradientProgress(6, shimmer=False)
        if storage.total:
            usage.set_fraction(storage.used / storage.total)
        recovery.append(usage)

        self.snapshots = SwitchRow(
            "Daily recovery snapshots",
            "Keep Btrfs / Timeshift points to roll back safely.",
            True,
        )
        recovery.append(self.snapshots)
        right_col.append(recovery)
        cols.attach(right_col, 1, 0, 1, 1)

        box.append(cols)
        return scroller

    def _build_profiles_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Apps & developer tools",
            "Choose any extra software bundles you'd like pre-installed. Everything here is optional.",
        )

        source = self._section(
            "Installation source",
            "Offline installs exactly what was prepared on this medium. Online can download the selected software.",
        )
        source_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self.offline_choice = ChoiceCard(
            "offline",
            "Offline",
            "Copy the prepared system; never contact the network.",
            "myelin-disk-symbolic",
            "Recommended",
        )
        self.online_choice = ChoiceCard(
            "online",
            "Online",
            "Download the selected software during installation.",
            "network-wireless-symbolic",
        )
        self.online_choice.set_group(self.offline_choice)
        self.offline_choice.connect("toggled", self._on_source_toggled)
        self.online_choice.connect("toggled", self._on_source_toggled)
        source_row.append(self.offline_choice)
        source_row.append(self.online_choice)
        source.append(source_row)
        if Path(media_root(), "setup", "netinstall").is_file():
            netinstall_note = Gtk.Label(
                label=(
                    "This medium omits the desktop packages. An offline installation would be "
                    "incomplete, so Online is preselected."
                ),
                xalign=0,
                wrap=True,
            )
            netinstall_note.add_css_class("myelin-warn-banner")
            source.append(netinstall_note)
            self.online_choice.set_active(True)
            self.online_install = True
        else:
            self.offline_choice.set_active(True)
        box.append(source)

        summary_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.bundle_summary = Gtk.Label(label="No extra packages selected", xalign=0)
        self.bundle_summary.add_css_class("myelin-pill")
        summary_row.append(self.bundle_summary)
        summary_row.append(Gtk.Box(hexpand=True))
        select_all = Gtk.Button(label="Select all")
        select_all.add_css_class("myelin-btn-ghost")
        select_all.connect("clicked", self._select_all_profiles)
        summary_row.append(select_all)
        clear = Gtk.Button(label="Clear")
        clear.add_css_class("myelin-btn-ghost")
        clear.connect("clicked", self._clear_profiles)
        summary_row.append(clear)
        box.append(summary_row)

        cols = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12, homogeneous=True)
        left_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, hexpand=True)
        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, hexpand=True)
        for idx, profile in enumerate(PROFILE_CATALOG):
            card = ProfileCard(profile, self._on_group_toggled, self._on_subgroup_toggled)
            card.set_valign(Gtk.Align.START)
            child_cbs = [cb for _name, _pkgs, cb in card.sub_checks]
            self.group_map[profile["id"]] = (card.group_cb, child_cbs)
            for sub_name, pkgs, cb in card.sub_checks:
                self.sub_checks.append((profile["id"], sub_name, pkgs, cb, card.group_cb))
            if idx % 2 == 0:
                left_col.append(card)
            else:
                right_col.append(card)
        cols.append(left_col)
        cols.append(right_col)
        box.append(cols)

        axon_hint = Gtk.Label(
            label="Powered by Axon: after setup, manage apps anytime with 'axon sync', 'axon search <app>', 'axon install <app>', and 'axon list'.",
            xalign=0,
            wrap=True,
        )
        axon_hint.add_css_class("myelin-info-banner")
        box.append(axon_hint)
        self.update_selection_summary()
        return scroller

    def _build_storage_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Where should we install?",
            "Pick the drive for MyelinOS. Everything on the chosen drive will be replaced.",
        )
        self.media_root = os.environ.get("MYELIN_MEDIA", "/run/media")
        self.selected_disk: DiskInfo | None = None
        self.disk_cards: list[tuple[DiskInfo, ChoiceCard]] = []

        warning = Gtk.Label(xalign=0, wrap=True)
        warning.add_css_class("myelin-warn-banner")
        warning.set_text(
            "Heads up: installing erases all files and partitions on the selected drive. "
            "Your live USB/ISO drive is hidden for safety."
        )
        box.append(warning)

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=14, row_spacing=12)

        drives_card = self._section("Available drives", "Select a target drive below.")
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        header.append(Gtk.Box(hexpand=True))
        part_btn = Gtk.Button(label="Partition Tool")
        part_btn.add_css_class("myelin-btn-ghost")
        part_btn.set_tooltip_text("Open cfdisk in a terminal to inspect or edit partitions")
        part_btn.connect("clicked", self._on_open_partition_tool)
        header.append(part_btn)
        refresh = Gtk.Button(label="Refresh")
        refresh.add_css_class("myelin-btn-ghost")
        refresh.connect("clicked", self._on_refresh_disks)
        header.append(refresh)
        drives_card.append(header)
        self.disk_list = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        drives_card.append(self.disk_list)
        self._refresh_disks()
        cols.attach(drives_card, 0, 0, 1, 1)

        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, hexpand=True)
        fs_card = self._section(
            "Filesystem format",
            "Btrfs enables compression and Timeshift recovery snapshots.",
        )
        self.fs_seg = SegmentedControl(
            [("btrfs", "Btrfs (Timeshift)"), ("ext4", "ext4"), ("xfs", "XFS")]
        )
        fs_card.append(self._labeled_control("Root filesystem", self.fs_seg))
        right_col.append(fs_card)

        self.custom_root_part = ""
        self.custom_esp_part = ""
        self.custom_home_part = ""
        self.custom_format_root = True

        self.custom_part_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        self.custom_part_box.add_css_class("myelin-info-banner")
        self.custom_part_label = Gtk.Label(label="", xalign=0, wrap=True, hexpand=True)
        reset_part_btn = Gtk.Button(label="Erase Whole Disk Instead")
        reset_part_btn.add_css_class("myelin-btn-ghost")
        reset_part_btn.connect("clicked", self._on_reset_custom_partitions)
        self.custom_part_box.append(self.custom_part_label)
        self.custom_part_box.append(reset_part_btn)
        self.custom_part_box.set_visible(False)
        right_col.append(self.custom_part_box)

        confirm = self._section(
            "Safety check",
            "Type the exact path of the drive you picked to unlock installation.",
        )
        self.disk_confirm = FloatingEntry(
            "Confirm drive path",
            placeholder="/dev/sda",
            validator=self._validate_disk_confirmation,
            help_text="Type the path shown on the left (e.g. /dev/sda).",
        )
        self.disk_confirm.entry.connect("changed", lambda _e: self._validate_inputs())
        confirm.append(self.disk_confirm)
        right_col.append(confirm)
        cols.attach(right_col, 1, 0, 1, 1)

        box.append(cols)
        return scroller

    def _validate_disk_confirmation(self, value: str) -> tuple[bool, str]:
        if self.selected_disk is None:
            return False, "Select a disk first."
        if value != self.selected_disk.path:
            return False, f"Type {self.selected_disk.path} exactly to confirm."
        if self.custom_root_part:
            return True, f"Confirmed. Using custom root {self.custom_root_part}."
        return True, "Confirmed. This disk will be erased."

    def _on_reset_custom_partitions(self, _button=None) -> None:
        self.custom_root_part = ""
        self.custom_esp_part = ""
        self.custom_home_part = ""
        self.custom_format_root = True
        self.custom_part_box.set_visible(False)
        self.disk_confirm.entry.set_text("")
        self._validate_inputs()

    def _on_refresh_disks(self, _button=None) -> None:
        self.disk_confirm.entry.set_text("")
        self._refresh_disks()
        self._validate_inputs()

    def _refresh_disks(self) -> None:
        for child in list(self.disk_list):
            self.disk_list.remove(child)
        self.disk_cards = []
        self.selected_disk = None
        disks = list_target_disks(self.media_root)
        if not disks:
            empty = Gtk.Label(label="No installable disks were found.", xalign=0)
            empty.add_css_class("myelin-muted")
            self.disk_list.append(empty)
            return
        group = None
        for disk in disks:
            bus = disk.transport or "unknown bus"
            if disk.partition_details:
                part_summary = ", ".join(disk.partition_details)
                body = f"{human_bytes(disk.size)} - {bus} - {disk.partitions} partition(s):\n{part_summary}"
            else:
                systems = ", ".join(disk.operating_systems) if disk.operating_systems else "Empty"
                body = f"{human_bytes(disk.size)} - {bus} - {disk.partitions} partition(s) - existing: {systems}"
            card = ChoiceCard(disk.path, f"{disk.model}  ({disk.path})", body, "myelin-disk-symbolic")
            if "usb" in disk.transport or disk.removable:
                card.set_tooltip_text("Removable disk")
            if group is None:
                group = card
            else:
                card.set_group(group)
            card.connect("toggled", self._on_disk_toggled, disk)
            self.disk_list.append(card)
            self.disk_cards.append((disk, card))

    def _on_disk_toggled(self, button: ChoiceCard, disk: DiskInfo) -> None:
        if not button.get_active():
            return
        self.selected_disk = disk
        if not getattr(self, "_applying_custom_parts", False):
            self.custom_root_part = ""
            self.custom_esp_part = ""
            self.custom_home_part = ""
            self.custom_format_root = True
            self.custom_part_box.set_visible(False)
            self.disk_confirm.entry.set_text("")
        self._validate_inputs()

    def _build_account_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Create your account",
            "Set up your personal login, administrator access, shell, and optional Git details.",
        )

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=14, row_spacing=12)

        left_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        account = self._section("About you", "Used to sign in to your desktop.")
        self.username_entry = FloatingEntry(
            "Username",
            placeholder="e.g. alex",
            validator=validate_username,
            help_text="Lowercase letters, numbers, '_' or '-'.",
        )
        account.append(self.username_entry)
        self.password_entry = FloatingEntry(
            "Password",
            placeholder="At least 8 characters",
            validator=lambda v: (
                len(v) >= 8,
                "Looks good." if len(v) >= 8 else ("Use at least 8 characters." if v else "Required."),
            ),
            strip=False,
        )
        self.password_entry.entry.set_visibility(False)
        self.password_entry.entry.set_input_purpose(Gtk.InputPurpose.PASSWORD)
        account.append(self.password_entry)
        self.password_confirm = FloatingEntry(
            "Confirm password",
            placeholder="Repeat your password",
            validator=lambda v: (
                bool(v) and v == self.password_entry.get_text(),
                ("Passwords match." if v == self.password_entry.get_text() else "Passwords do not match.")
                if v
                else "Repeat the password.",
            ),
            strip=False,
        )
        self.password_confirm.entry.set_visibility(False)
        self.password_confirm.entry.set_input_purpose(Gtk.InputPurpose.PASSWORD)
        account.append(self.password_confirm)
        self.strength_bar = GradientProgress(6, shimmer=False)
        account.append(self.strength_bar)
        self.strength_label = Gtk.Label(label="", xalign=0)
        self.strength_label.add_css_class("myelin-muted")
        account.append(self.strength_label)
        self.username_entry.entry.connect("changed", lambda _e: self._validate_inputs())
        self.password_entry.entry.connect("changed", self._on_password_changed)
        self.password_confirm.entry.connect("changed", lambda _e: self._validate_inputs())
        left_col.append(account)

        admin = self._section("Administrator access")
        self.same_root_pw = SwitchRow(
            "Use the same password for admin",
            "Recommended for single-user machines.",
            True,
            on_changed=self._on_same_root_toggled,
        )
        admin.append(self.same_root_pw)
        self.root_password_entry = FloatingEntry(
            "Admin password",
            placeholder="At least 8 characters",
            validator=lambda v: (
                self.same_root_pw.get_active() or len(v) >= 8,
                "Use at least 8 characters." if v else "Required.",
            ),
            strip=False,
        )
        self.root_password_entry.set_sensitive(False)
        self.root_password_entry.entry.set_visibility(False)
        self.root_password_entry.entry.set_input_purpose(Gtk.InputPurpose.PASSWORD)
        self.root_password_entry.entry.connect("changed", lambda _e: self._validate_inputs())
        admin.append(self.root_password_entry)
        left_col.append(admin)
        cols.attach(left_col, 0, 0, 1, 1)

        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        shell = self._section("Shell & power")
        self.shell_seg = SegmentedControl(
            [("/bin/bash", "Bash"), ("/usr/bin/zsh", "Zsh"), ("/usr/bin/fish", "Fish")]
        )
        shell.append(self._labeled_control("Default shell", self.shell_seg))
        self.power_seg = SegmentedControl(
            [("balanced", "Balanced"), ("performance", "Performance"), ("power-saver", "Saver")]
        )
        shell.append(self._labeled_control("Power profile", self.power_seg))
        right_col.append(shell)

        git = self._section("Git profile (optional)", "Pre-fills user.name and user.email for commits.")
        self.git_name_entry = FloatingEntry(
            "Full name",
            placeholder="e.g. Alex Rivera",
        )
        self.git_email_entry = FloatingEntry(
            "Email address",
            placeholder="e.g. alex@example.com",
            validator=validate_email,
        )
        self.git_email_entry.entry.connect("changed", lambda _e: self._validate_inputs())
        git.append(self.git_name_entry)
        git.append(self.git_email_entry)
        right_col.append(git)

        extras = self._section("Quick extras")
        self.flatpak = SwitchRow(
            "Enable Flathub",
            "Ready to install desktop apps via Flatpak.",
            True,
        )
        self.ssh_agent = SwitchRow(
            "Start SSH agent",
            "Remember SSH keys during your desktop session.",
            True,
        )
        extras.append(self.flatpak)
        extras.append(self.ssh_agent)
        right_col.append(extras)
        cols.attach(right_col, 1, 0, 1, 1)

        box.append(cols)
        return scroller

    def _build_review_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Ready to install",
            "Take a quick look at your choices before we begin.",
        )

        self.review_error = Gtk.Label(xalign=0, wrap=True, visible=False)
        self.review_error.add_css_class("myelin-error-banner")
        box.append(self.review_error)

        cols = Gtk.Grid(column_homogeneous=True, column_spacing=12, row_spacing=10)

        left_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        identity = self._section("You & your device")
        identity.append(self._review_row("Computer name", "device", 0))
        identity.append(self._review_row("Account", "account", 2))
        left_col.append(identity)

        storage = self._section("Where to install")
        storage.append(self._review_row("Target drive", "disk", 1))
        left_col.append(storage)

        privacy = self._section("Privacy & safety")
        privacy.append(self._review_row("Isolation tier", "tier", 4))
        privacy.append(self._review_row("Telemetry", "telemetry", 4))
        privacy.append(self._review_row("Location", "location", 4))
        privacy.append(self._review_row("Snapshots", "snapshots", 4))
        left_col.append(privacy)
        cols.attach(left_col, 0, 0, 1, 1)

        right_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, hexpand=True)
        desktop = self._section("Look & region")
        desktop.append(self._review_row("Theme", "theme", 3))
        desktop.append(self._review_row("Accent", "accent", 3))
        desktop.append(self._review_row("Display", "display", 3))
        desktop.append(self._review_row("Keyboard", "keyboard", 3))
        right_col.append(desktop)

        software = self._section("Apps & tools")
        software.append(self._review_row("Profiles", "profiles", 5))
        software.append(self._review_row("Packages", "packages", 5))
        software.append(self._review_row("Package source", "source", 5))
        right_col.append(software)

        developer = self._section("Developer setup")
        developer.append(self._review_row("Shell", "shell", 2))
        developer.append(self._review_row("Power", "power", 2))
        developer.append(self._review_row("Git", "git", 2))
        developer.append(self._review_row("Extras", "extras", 2))
        right_col.append(developer)
        cols.attach(right_col, 1, 0, 1, 1)

        box.append(cols)

        note = Gtk.Label(
            label=(
                "Clicking Install MyelinOS will erase the chosen drive, copy your system, and set up "
                "your selected tools. This usually takes a few minutes."
            ),
            xalign=0,
            wrap=True,
        )
        note.add_css_class("myelin-info-banner")
        box.append(note)
        return scroller

    def _build_installing_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "Installing MyelinOS",
            "We're applying your choices and installing the selected software. Keep this window open.",
        )
        self.progress_panel = ProgressPanel()
        box.append(self.progress_panel)
        self.carousel = FeatureCarousel(FEATURE_TIPS)
        box.append(self.carousel)
        self.log_drawer = LogDrawer()
        box.append(self.log_drawer)
        note = Gtk.Label(label="Do not power off the device while the installation is running.", xalign=0, wrap=True)
        note.add_css_class("myelin-warn-banner")
        box.append(note)
        return scroller

    def _build_ready_page(self) -> Gtk.Widget:
        scroller, box = self._page_scaffold(
            "You're all set",
            "Your desktop is configured and the selected software is installed.",
        )
        self.completion = CompletionBadge()
        box.append(self.completion)
        self.ready_title = Gtk.Label(label="MyelinOS is ready", xalign=0)
        self.ready_title.add_css_class("myelin-page-title")
        box.append(self.ready_title)

        self.ready_summary = GlassCard(spacing=10)
        self.ready_packages = Gtk.Label(label="", xalign=0, wrap=True)
        self.ready_packages.add_css_class("myelin-summary-value")
        self.ready_profiles = Gtk.Label(label="", xalign=0, wrap=True)
        self.ready_profiles.add_css_class("myelin-muted")
        self.ready_summary.append(self.ready_packages)
        self.ready_summary.append(self.ready_profiles)
        box.append(self.ready_summary)

        axon_card = self._section("Using Axon (package manager)")
        axon_cmds = Gtk.Label(
            label=(
                "Sync repos:   axon sync\n"
                "Search apps:  axon search <name>\n"
                "Install app:  axon install <name>\n"
                "Remove app:   axon remove <name>\n"
                "List apps:    axon list"
            ),
            xalign=0,
            wrap=True,
        )
        axon_cmds.add_css_class("myelin-muted")
        axon_card.append(axon_cmds)
        box.append(axon_card)

        self.ready_warning = Gtk.Label(xalign=0, wrap=True, visible=False)
        self.ready_warning.add_css_class("myelin-warn-banner")
        box.append(self.ready_warning)

        self.security_btn = Gtk.Button(label="Open Security Center")
        self.security_btn.add_css_class("myelin-btn-secondary")
        self.security_btn.set_visible(False)
        self.security_btn.connect("clicked", self._open_security_center)
        box.append(self.security_btn)

        hint = Gtk.Label(
            label="You can revisit these settings later in GNOME Settings and the MyelinOS Security Center.",
            xalign=0,
            wrap=True,
        )
        hint.add_css_class("myelin-muted")
        box.append(hint)
        return scroller

    def _review_row(self, label: str, key: str, step: int) -> Gtk.Box:
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        row.add_css_class("myelin-summary-row")
        name = Gtk.Label(label=label, xalign=0)
        name.add_css_class("myelin-summary-label")
        name.set_size_request(110, -1)
        value = Gtk.Label(label="", xalign=0, wrap=True, hexpand=True)
        value.add_css_class("myelin-summary-value")
        edit = Gtk.Button(label="Edit")
        edit.add_css_class("myelin-btn-ghost")
        edit.connect("clicked", lambda _button: self._edit_from_review(step))
        row.append(name)
        row.append(value)
        row.append(edit)
        self.review_values[key] = value
        return row

    # -- navigation -------------------------------------------------------

    def _on_step_clicked(self, index: int) -> None:
        if self.installing or self._current_page in ("installing", "ready"):
            return
        if index <= self._current_step or index in self.visited:
            self._editing_from_review = False
            self._select_step(index)
        elif index == self._current_step + 1 and self._page_valid(self._current_page):
            self._editing_from_review = False
            self._select_step(index)

    def _select_step(self, index: int, page: str | None = None) -> None:
        index = max(0, min(len(STEPS) - 1, index))
        self._current_step = index
        self.visited.add(index)
        if page is None:
            page = STEPS[index].id if index < len(STEPS) - 1 else "review"
        if page in ("review", "installing", "ready"):
            index = len(STEPS) - 1
            self._current_step = index
        self.stepper.set_current(index)
        self.step_pill.set_text(f"Step {index + 1} of {len(STEPS)}")
        self.stack.set_visible_child_name(page)
        self._current_page = page
        if page == "review":
            self._refresh_review()
        if page == "installing":
            self.carousel.start()
        if page == "ready":
            self.carousel.stop()
            self.completion.play()
        self._update_footer()
        self._validate_inputs()

    def _update_footer(self) -> None:
        page = self._current_page
        if self.installing or page == "installing":
            self.footer_status.set_text("Installing. Do not power off your device.")
            self.footer_status.set_visible(True)
            self.back_btn.set_visible(False)
            self.next_btn.set_visible(True)
            self.next_btn.set_label("Installing...")
            self.next_btn.set_sensitive(False)
        elif page == "ready":
            self.footer_status.set_visible(False)
            self.back_btn.set_visible(False)
            self.next_btn.set_visible(True)
            self.next_btn.set_label("Reboot now")
            self.next_btn.set_sensitive(True)
        elif page == "review":
            self.footer_status.set_visible(False)
            self.back_btn.set_visible(True)
            self.back_btn.set_sensitive(True)
            self.next_btn.set_visible(True)
            self.next_btn.set_label("Install MyelinOS")
            self.next_btn.set_sensitive(self._validate_inputs())
        else:
            self.footer_status.set_visible(False)
            self.back_btn.set_visible(self._current_step > 0)
            self.back_btn.set_sensitive(self._current_step > 0)
            self.next_btn.set_visible(True)
            self.next_btn.set_label("Continue")
            self.next_btn.set_sensitive(self._validate_inputs())

    def _on_same_root_toggled(self, active: bool) -> None:
        self.root_password_entry.set_sensitive(not active)
        self._validate_inputs()

    def _account_valid(self) -> bool:
        if not hasattr(self, "username_entry"):
            return True
        password = self.password_entry.get_text()
        root_ok = (
            self.same_root_pw.get_active()
            or len(self.root_password_entry.get_text()) >= 8
        )
        return (
            self.username_entry.is_valid()
            and len(password) >= 8
            and password == self.password_confirm.get_text()
            and root_ok
            and self.git_email_entry.is_valid()
        )

    def _all_valid(self) -> bool:
        return (
            self.nick_entry.is_valid()
            and self.git_email_entry.is_valid()
            and self._page_valid("storage")
            and self._account_valid()
        )

    def _page_valid(self, page: str) -> bool:
        if page == "welcome":
            return self.nick_entry.is_valid()
        if page == "storage":
            return (
                self.selected_disk is not None
                and self.disk_confirm.get_text() == self.selected_disk.path
            )
        if page == "account":
            return self._account_valid()
        if page in ("appearance", "security", "profiles"):
            return True
        return self._all_valid()

    def _page_hint(self, page: str) -> str:
        if page == "welcome" and not self.nick_entry.is_valid():
            return "Enter a valid device hostname."
        if page == "storage":
            if self.selected_disk is None:
                return "Select a target disk."
            if self.disk_confirm.get_text() != self.selected_disk.path:
                return f"Type {self.selected_disk.path} to confirm."
        if page == "account":
            if not self.username_entry.is_valid():
                return "Enter a valid login name."
            pw = self.password_entry.get_text()
            if len(pw) < 8:
                return "Password must be at least 8 characters."
            if pw != self.password_confirm.get_text():
                return "Passwords do not match."
            if not self.same_root_pw.get_active() and len(self.root_password_entry.get_text()) < 8:
                return "Root password must be at least 8 characters."
            if not self.git_email_entry.is_valid():
                return "Enter a valid Git email address."
        return ""

    def _validate_inputs(self) -> bool:
        valid = self._page_valid(self._current_page)
        if not self.installing and self._current_page not in ("ready", "installing"):
            self.next_btn.set_sensitive(valid)
            if hasattr(self, "footer_status"):
                self.footer_status.set_text("" if valid else self._page_hint(self._current_page))
        return valid

    def on_next(self, _button=None) -> None:
        if self.installing:
            return
        if self._current_page == "ready":
            self._enter_desktop()
            return
        if self._current_page == "review":
            self.on_apply()
            return
        if not self._validate_inputs():
            page = self._current_page
            if page == "welcome":
                self.nick_entry.show_validation()
            elif page == "storage":
                self.disk_confirm.show_validation()
            elif page == "account":
                self.username_entry.show_validation()
                self.password_entry.show_validation()
                self.password_confirm.show_validation()
                self.root_password_entry.show_validation()
                self.git_email_entry.show_validation()
            return
        if self._editing_from_review:
            self._editing_from_review = False
            self._select_step(len(STEPS) - 1, "review")
            return
        if self._current_step < len(STEPS) - 1:
            self._select_step(self._current_step + 1)

    def on_back(self, _button=None) -> None:
        if self.installing or self._current_page == "ready":
            return
        if self._current_page == "review":
            self._select_step(5, "profiles")
            return
        if self._editing_from_review:
            self._editing_from_review = False
            self._select_step(len(STEPS) - 1, "review")
            return
        if self._current_step > 0:
            self._select_step(self._current_step - 1)

    def _edit_from_review(self, step: int) -> None:
        self._editing_from_review = True
        self._select_step(step, STEPS[step].id)

    def _on_open_partition_tool(self, _button=None) -> None:
        self._open_partition_tool_dialog()

    def _open_partition_tool_dialog(self) -> None:
        disks = list_target_disks(self.media_root)
        if not disks:
            self._launch_terminal()
            return

        win = Gtk.Window(
            title="Easy Partition Tool",
            transient_for=self,
            default_width=860,
            default_height=560,
        )
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        root.set_margin_top(14)
        root.set_margin_bottom(14)
        root.set_margin_start(14)
        root.set_margin_end(14)

        top_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        top_bar.append(Gtk.Label(label="Drive:", xalign=0))
        disk_labels = [f"{d.model} ({d.path}) - {human_bytes(d.size)}" for d in disks]
        disk_dd = Gtk.DropDown.new_from_strings(disk_labels)
        disk_dd.set_hexpand(True)
        if self.selected_disk is not None:
            for idx, d in enumerate(disks):
                if d.path == self.selected_disk.path:
                    disk_dd.set_selected(idx)
                    break
        top_bar.append(disk_dd)

        auto_btn = Gtk.Button(label="Auto-Setup Drive (Guided)")
        auto_btn.add_css_class("myelin-btn-primary")
        top_bar.append(auto_btn)

        adv_btn = Gtk.Button(label="Advanced (cfdisk)")
        adv_btn.add_css_class("myelin-btn-ghost")
        top_bar.append(adv_btn)
        root.append(top_bar)

        hint = Gtk.Label(
            label="Pick a partition to use for System (/) and EFI Boot (/boot/efi), or click Auto-Setup Drive for a 1-click GPT layout.",
            xalign=0,
            wrap=True,
        )
        hint.add_css_class("myelin-muted")
        root.append(hint)

        bar_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=4)
        bar_box.set_size_request(-1, 34)
        root.append(bar_box)

        scroller = Gtk.ScrolledWindow(vexpand=True, hexpand=True)
        part_list = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        scroller.set_child(part_list)
        root.append(scroller)

        status_lbl = Gtk.Label(label="", xalign=0, wrap=True)
        status_lbl.add_css_class("myelin-muted")
        root.append(status_lbl)

        btn_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        add_btn = Gtk.Button(label="+ New Partition")
        add_btn.add_css_class("myelin-btn-secondary")
        edit_btn = Gtk.Button(label="Assign / Format")
        edit_btn.add_css_class("myelin-btn-secondary")
        del_btn = Gtk.Button(label="- Delete")
        del_btn.add_css_class("myelin-btn-ghost")
        spacer = Gtk.Box(hexpand=True)
        cancel_btn = Gtk.Button(label="Cancel")
        cancel_btn.add_css_class("myelin-btn-ghost")
        apply_btn = Gtk.Button(label="Use These Partitions")
        apply_btn.add_css_class("myelin-btn-primary")
        for b in (add_btn, edit_btn, del_btn, spacer, cancel_btn, apply_btn):
            btn_row.append(b)
        root.append(btn_row)
        win.set_child(root)

        state: dict = {
            "parts": [],
            "selected": None,
            "roles": {},
            "format": {},
            "fs": {},
        }
        if self.custom_root_part:
            state["roles"][self.custom_root_part] = "/"
            state["format"][self.custom_root_part] = self.custom_format_root
            state["fs"][self.custom_root_part] = self.fs_seg.get_selected() or "btrfs"
        if self.custom_esp_part:
            state["roles"][self.custom_esp_part] = "/boot/efi"
        if self.custom_home_part:
            state["roles"][self.custom_home_part] = "/home"

        def current_disk() -> DiskInfo:
            return disks[disk_dd.get_selected()]

        def read_partitions(disk_path: str) -> list[dict]:
            res = subprocess.run(
                ["lsblk", "-J", "-b", "-o", "NAME,PATH,SIZE,FSTYPE,PARTTYPENAME,MOUNTPOINT", disk_path],
                capture_output=True,
                text=True,
                timeout=5,
                check=False,
            )
            if res.returncode != 0 or not res.stdout.strip():
                return []
            try:
                data = json.loads(res.stdout)
            except ValueError:
                return []
            devs = data.get("blockdevices", [])
            if not devs:
                return []
            return devs[0].get("children", []) or []

        def refresh_view() -> None:
            for child in list(bar_box):
                bar_box.remove(child)
            for child in list(part_list):
                part_list.remove(child)
            d = current_disk()
            parts = read_partitions(d.path)
            state["parts"] = parts
            if not parts:
                lbl = Gtk.Label(
                    label="This drive has no partitions yet. Click 'Auto-Setup Drive (Guided)' or '+ New Partition'.",
                    xalign=0,
                    wrap=True,
                )
                lbl.add_css_class("myelin-muted")
                part_list.append(lbl)
                bar_lbl = Gtk.Label(label=f"Unallocated: {human_bytes(d.size)}", hexpand=True)
                bar_lbl.add_css_class("myelin-card")
                bar_box.append(bar_lbl)
                state["selected"] = None
                return

            used_bytes = sum(int(p.get("size") or 0) for p in parts)
            for p in parts:
                sz = int(p.get("size") or 0)
                fs = p.get("fstype") or "unformatted"
                name = p.get("name") or p.get("path")
                chip = Gtk.Label(label=f"{name}\n{fs} ({human_bytes(sz)})", hexpand=True)
                chip.add_css_class("myelin-card")
                bar_box.append(chip)
            if d.size > used_bytes + (8 * 1024 * 1024):
                free_b = d.size - used_bytes
                chip = Gtk.Label(label=f"Free\n{human_bytes(free_b)}", hexpand=True)
                chip.add_css_class("myelin-muted")
                bar_box.append(chip)

            group = None
            first_path = None
            for p in parts:
                ppath = p.get("path") or f"/dev/{p.get('name')}"
                if first_path is None:
                    first_path = ppath
                sz = int(p.get("size") or 0)
                fs = state["fs"].get(ppath) or p.get("fstype") or "unformatted"
                role = state["roles"].get(ppath, "Unused")
                fmt = "Format" if state["format"].get(ppath, role == "/") else "Keep"
                title = f"{ppath}  ({human_bytes(sz)})"
                subtitle = f"Filesystem: {fs}  ·  Mount: {role}  ·  {fmt}"
                card = ChoiceCard(ppath, title, subtitle, "myelin-disk-symbolic")
                if group is None:
                    group = card
                else:
                    card.set_group(group)
                if state["selected"] == ppath:
                    card.set_active(True)
                card.connect("toggled", lambda b, path=ppath: state.__setitem__("selected", path) if b.get_active() else None)
                part_list.append(card)
            if state["selected"] is None and first_path:
                state["selected"] = first_path
                if group is not None:
                    group.set_active(True)

        def on_auto_setup(_b=None) -> None:
            d = current_disk()
            status_lbl.set_text(f"Partitioning {d.path} with GPT (128 MiB EFI + Root)...")
            script = "label: gpt\nsize=128MiB, type=uefi\ntype=linux\n"
            res = subprocess.run(["/sbin/sfdisk", "--lock=yes", d.path], input=script, text=True, capture_output=True)
            if res.returncode != 0:
                status_lbl.set_text(f"Partitioning failed: {res.stderr.strip()}")
                return
            subprocess.run(["/sbin/blockdev", "--rereadpt", d.path], check=False)
            time.sleep(0.5)
            parts = read_partitions(d.path)
            if len(parts) >= 2:
                esp_p = parts[0].get("path")
                root_p = parts[1].get("path")
                subprocess.run(["/sbin/mkfs.fat", "-F", "32", esp_p], check=False)
                state["roles"] = {esp_p: "/boot/efi", root_p: "/"}
                state["format"] = {root_p: True, esp_p: False}
                state["fs"] = {esp_p: "vfat", root_p: self.fs_seg.get_selected() or "btrfs"}
                status_lbl.set_text(f"Ready: {esp_p} -> /boot/efi, {root_p} -> /")
            refresh_view()

        def on_add_part(_b=None) -> None:
            d = current_disk()
            dlg = Gtk.Window(title="New Partition", transient_for=win, modal=True, default_width=380)
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
            box.set_margin_top(14)
            box.set_margin_bottom(14)
            box.set_margin_start(14)
            box.set_margin_end(14)
            size_entry = Gtk.Entry()
            size_entry.set_placeholder_text("Size in MiB (leave blank for all free space)")
            fs_dd = Gtk.DropDown.new_from_strings(["btrfs", "ext4", "xfs", "vfat (EFI)"])
            role_dd = Gtk.DropDown.new_from_strings(["/", "/boot/efi", "/home", "Unused"])
            box.append(Gtk.Label(label="Size (MiB, optional):", xalign=0))
            box.append(size_entry)
            box.append(Gtk.Label(label="Filesystem:", xalign=0))
            box.append(fs_dd)
            box.append(Gtk.Label(label="Use as (Mount point):", xalign=0))
            box.append(role_dd)
            ok_b = Gtk.Button(label="Create Partition")
            ok_b.add_css_class("myelin-btn-primary")
            box.append(ok_b)
            dlg.set_child(box)

            def do_create(_btn=None) -> None:
                sz = size_entry.get_text().strip()
                fs_choice = ["btrfs", "ext4", "xfs", "vfat"][fs_dd.get_selected()]
                role_choice = ["/", "/boot/efi", "/home", "Unused"][role_dd.get_selected()]
                ptype = "uefi" if (fs_choice == "vfat" or role_choice == "/boot/efi") else "linux"
                line = f"size={sz}MiB, type={ptype}\n" if sz.isdigit() else f"type={ptype}\n"
                if not state["parts"]:
                    line = "label: gpt\n" + line
                    cmd = ["/sbin/sfdisk", "--lock=yes", d.path]
                else:
                    cmd = ["/sbin/sfdisk", "--append", "--lock=yes", d.path]
                res = subprocess.run(cmd, input=line, text=True, capture_output=True)
                if res.returncode != 0:
                    status_lbl.set_text(f"Create failed: {res.stderr.strip()}")
                    dlg.close()
                    return
                subprocess.run(["/sbin/blockdev", "--rereadpt", d.path], check=False)
                time.sleep(0.5)
                new_parts = read_partitions(d.path)
                if new_parts:
                    new_p = new_parts[-1].get("path")
                    if fs_choice == "vfat":
                        subprocess.run(["/sbin/mkfs.fat", "-F", "32", new_p], check=False)
                    elif fs_choice == "ext4":
                        subprocess.run(["/sbin/mke2fs", "-q", "-t", "ext4", new_p], check=False)
                    elif fs_choice == "xfs" and os.path.exists("/sbin/mkfs.xfs"):
                        subprocess.run(["/sbin/mkfs.xfs", "-f", new_p], check=False)
                    elif fs_choice == "btrfs" and os.path.exists("/sbin/mkfs.btrfs"):
                        subprocess.run(["/sbin/mkfs.btrfs", "-f", new_p], check=False)
                    if role_choice != "Unused":
                        for k, v in list(state["roles"].items()):
                            if v == role_choice:
                                del state["roles"][k]
                        state["roles"][new_p] = role_choice
                        state["format"][new_p] = role_choice == "/"
                        state["fs"][new_p] = fs_choice
                dlg.close()
                refresh_view()

            ok_b.connect("clicked", do_create)
            dlg.present()

        def on_edit_part(_b=None) -> None:
            ppath = state.get("selected")
            if not ppath:
                status_lbl.set_text("Select a partition first.")
                return
            dlg = Gtk.Window(title=f"Configure {ppath}", transient_for=win, modal=True, default_width=360)
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
            box.set_margin_top(14)
            box.set_margin_bottom(14)
            box.set_margin_start(14)
            box.set_margin_end(14)
            role_opts = ["/", "/boot/efi", "/home", "Unused"]
            role_dd = Gtk.DropDown.new_from_strings(role_opts)
            cur_role = state["roles"].get(ppath, "Unused")
            if cur_role in role_opts:
                role_dd.set_selected(role_opts.index(cur_role))
            fs_opts = ["btrfs", "ext4", "xfs", "vfat"]
            fs_dd = Gtk.DropDown.new_from_strings(fs_opts)
            cur_fs = state["fs"].get(ppath, "btrfs")
            if cur_fs in fs_opts:
                fs_dd.set_selected(fs_opts.index(cur_fs))
            fmt_cb = Gtk.CheckButton(label="Format partition before installing")
            fmt_cb.set_active(state["format"].get(ppath, True))
            save_b = Gtk.Button(label="Save")
            save_b.add_css_class("myelin-btn-primary")
            for w in (Gtk.Label(label="Mount point:", xalign=0), role_dd, Gtk.Label(label="Filesystem:", xalign=0), fs_dd, fmt_cb, save_b):
                box.append(w)
            dlg.set_child(box)

            def do_save(_btn=None) -> None:
                r_val = role_opts[role_dd.get_selected()]
                f_val = fs_opts[fs_dd.get_selected()]
                if r_val == "Unused":
                    state["roles"].pop(ppath, None)
                else:
                    for k, v in list(state["roles"].items()):
                        if v == r_val:
                            del state["roles"][k]
                    state["roles"][ppath] = r_val
                state["fs"][ppath] = f_val
                state["format"][ppath] = fmt_cb.get_active()
                dlg.close()
                refresh_view()

            save_b.connect("clicked", do_save)
            dlg.present()

        def on_del_part(_b=None) -> None:
            ppath = state.get("selected")
            d = current_disk()
            if not ppath:
                return
            num = "".join(ch for ch in ppath.rsplit("/", 1)[-1] if ch.isdigit())
            if not num:
                return
            subprocess.run(["/sbin/sfdisk", "--delete", d.path, num], check=False)
            subprocess.run(["/sbin/blockdev", "--rereadpt", d.path], check=False)
            state["roles"].pop(ppath, None)
            state["selected"] = None
            time.sleep(0.4)
            refresh_view()

        def on_apply_parts(_b=None) -> None:
            d = current_disk()
            root_p = next((p for p, r in state["roles"].items() if r == "/"), "")
            esp_p = next((p for p, r in state["roles"].items() if r == "/boot/efi"), "")
            home_p = next((p for p, r in state["roles"].items() if r == "/home"), "")
            if not root_p:
                status_lbl.set_text("Please assign at least one partition as '/' (System Root).")
                return
            self._applying_custom_parts = True
            try:
                self._refresh_disks()
                for disk, card in self.disk_cards:
                    if disk.path == d.path:
                        card.set_active(True)
                        self.selected_disk = disk
                        break
                self.custom_root_part = root_p
                self.custom_esp_part = esp_p
                self.custom_home_part = home_p
                self.custom_format_root = state["format"].get(root_p, True)
                chosen_fs = state["fs"].get(root_p)
                if chosen_fs in ("btrfs", "ext4", "xfs"):
                    self.fs_seg.set_selected(chosen_fs)
                summary = f"Custom partitions: / -> {root_p}"
                if esp_p:
                    summary += f" · /boot/efi -> {esp_p}"
                if home_p:
                    summary += f" · /home -> {home_p}"
                self.custom_part_label.set_text(summary)
                self.custom_part_box.set_visible(True)
                self.disk_confirm.entry.set_text(d.path)
            finally:
                self._applying_custom_parts = False
            self._validate_inputs()
            win.close()

        disk_dd.connect("notify::selected", lambda _dd, _p: refresh_view())
        auto_btn.connect("clicked", on_auto_setup)
        adv_btn.connect("clicked", lambda _b: self._launch_terminal([shutil.which("cfdisk") or "/sbin/cfdisk", current_disk().path]))
        add_btn.connect("clicked", on_add_part)
        edit_btn.connect("clicked", on_edit_part)
        del_btn.connect("clicked", on_del_part)
        cancel_btn.connect("clicked", lambda _b: win.close())
        apply_btn.connect("clicked", on_apply_parts)

        refresh_view()
        win.present()

    def _launch_terminal(self, command: list[str] | None = None) -> None:
        env = os.environ.copy()
        env["PATH"] = "/bin:/sbin:/usr/bin:/usr/sbin"
        env.setdefault("SHELL", "/bin/sh")
        env.setdefault("HOME", "/root")
        if env.get("LANG", "C") in ("", "C", "POSIX"):
            env["LANG"] = "C.UTF-8"
        if env.get("LC_ALL", "C") in ("", "C", "POSIX"):
            env["LC_ALL"] = "C.UTF-8"
        env["TERM"] = env.get("TERM") or "xterm-256color"
        if command is None:
            self._open_builtin_terminal(None, env)
            return
        for terminal in ("foot", "kgx", "gnome-terminal", "xterm"):
            path = shutil.which(terminal, path=env["PATH"])
            if not path:
                continue
            argv = [path]
            if command:
                if terminal in ("foot", "xterm"):
                    argv.extend(command)
                else:
                    argv.append("--")
                    argv.extend(command)
            elif terminal == "foot":
                argv.append("/bin/sh")
            try:
                proc = subprocess.Popen(argv, env=env, start_new_session=True)
                time.sleep(0.15)
                if proc.poll() not in (None, 0):
                    continue
            except OSError:
                continue
            return
        self._open_builtin_terminal(command, env)

    def _open_builtin_terminal(
        self, command: list[str] | None = None, env: dict[str, str] | None = None
    ) -> None:
        win = Gtk.Window(
            title="MyelinOS Live Shell",
            transient_for=self,
            default_width=860,
            default_height=520,
        )
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        root.set_margin_top(10)
        root.set_margin_bottom(10)
        root.set_margin_start(10)
        root.set_margin_end(10)

        scroller = Gtk.ScrolledWindow(vexpand=True, hexpand=True)
        view = Gtk.TextView(editable=False, monospace=True, wrap_mode=Gtk.WrapMode.CHAR)
        buf = view.get_buffer()
        scroller.set_child(view)
        root.append(scroller)

        ctrl_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        cmd_entry = Gtk.Entry(hexpand=True)
        cmd_entry.set_placeholder_text("Enter shell command (e.g. lsblk, findmnt, ip addr)...")
        send_btn = Gtk.Button(label="Run")
        int_btn = Gtk.Button(label="Ctrl+C")
        close_btn = Gtk.Button(label="Close")
        ctrl_row.append(cmd_entry)
        ctrl_row.append(send_btn)
        ctrl_row.append(int_btn)
        ctrl_row.append(close_btn)
        root.append(ctrl_row)
        win.set_child(root)

        ansi_re = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07")
        master_fd, slave_fd = pty.openpty()
        os.set_blocking(master_fd, False)
        argv = command if command else ["/bin/sh", "-i"]
        proc = subprocess.Popen(
            argv,
            stdin=slave_fd,
            stdout=slave_fd,
            stderr=slave_fd,
            env=env or os.environ.copy(),
            start_new_session=True,
        )
        os.close(slave_fd)

        def append_text(text: str) -> None:
            clean = ansi_re.sub("", text).replace("\r\n", "\n").replace("\r", "")
            end = buf.get_end_iter()
            buf.insert(end, clean)
            mark = buf.create_mark(None, buf.get_end_iter(), False)
            view.scroll_to_mark(mark, 0.0, False, 0.0, 1.0)

        def on_pty_io(_source, _cond) -> bool:
            try:
                data = os.read(master_fd, 4096)
            except BlockingIOError:
                return True
            except OSError:
                return False
            if not data:
                return False
            append_text(data.decode("utf-8", errors="replace"))
            return True

        watch_id = GLib.io_add_watch(master_fd, GLib.IOCondition.IN | GLib.IOCondition.HUP, on_pty_io)

        def send_cmd(_w=None) -> None:
            txt = cmd_entry.get_text()
            cmd_entry.set_text("")
            try:
                os.write(master_fd, (txt + "\n").encode("utf-8"))
            except OSError:
                pass

        def send_int(_w=None) -> None:
            try:
                os.killpg(proc.pid, signal.SIGINT)
            except OSError:
                pass

        def cleanup(_w=None) -> bool:
            GLib.source_remove(watch_id)
            try:
                os.close(master_fd)
            except OSError:
                pass
            if proc.poll() is None:
                proc.terminate()
            return False

        cmd_entry.connect("activate", send_cmd)
        send_btn.connect("clicked", send_cmd)
        int_btn.connect("clicked", send_int)
        close_btn.connect("clicked", lambda _b: win.close())
        win.connect("close-request", cleanup)
        win.present()
        cmd_entry.grab_focus()

    def _on_key_pressed(self, _controller, keyval, _keycode, state) -> bool:
        if keyval == Gdk.KEY_F10 and state & Gdk.ModifierType.SHIFT_MASK:
            self._launch_terminal()
            return True
        if keyval == Gdk.KEY_Escape:
            if self._current_page == "installing" and self.log_drawer.is_open():
                self.log_drawer.set_open(False)
                return True
            if not self.installing and self._current_page != "ready":
                self.on_back()
                return True
            return False
        if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter) and not (state & Gdk.ModifierType.SHIFT_MASK):
            focus = self.get_focus()
            if isinstance(focus, (Gtk.Entry, Gtk.DropDown, Gtk.CheckButton, Gtk.ToggleButton, Gtk.Switch)):
                return False
            self.on_next()
            return True
        if keyval == Gdk.KEY_l and state & Gdk.ModifierType.CONTROL_MASK:
            if self._current_page == "installing":
                self.log_drawer.set_open(not self.log_drawer.is_open())
                return True
        return False

    def _on_close_request(self, _window) -> bool:
        return not self._allow_close

    def _release_session(self) -> None:
        self._lockdown.restore()
        app = self.get_application()
        if app is not None and self._inhibit:
            app.uninhibit(self._inhibit)
            self._inhibit = 0

    # -- selection state --------------------------------------------------

    def _on_scheme_toggled(self, button: ChoiceCard) -> None:
        if button.get_active():
            self.scheme_selected = button.value

    def _on_accent_toggled(self, button: AccentSwatch, name: str) -> None:
        if button.get_active():
            self.accent_selected = name

    def _on_tier_toggled(self, button: ChoiceCard, value: str) -> None:
        if button.get_active():
            self.tier_selected = value

    def _on_source_toggled(self, button: ChoiceCard) -> None:
        if not button.get_active():
            return
        self.online_install = button.value == "online"
        if self._current_page == "review":
            self._refresh_review()

    def _on_password_changed(self, _entry) -> None:
        value = self.password_entry.get_text()
        fraction, label = password_strength(value)
        self.strength_bar.set_fraction(fraction)
        self.strength_label.set_text(label if value else "")
        if self.password_confirm._touched or self.password_confirm.get_text():
            self.password_confirm._validate(show=True)
        self._validate_inputs()

    def _on_group_toggled(self, group_cb: Gtk.CheckButton, prof_id: str) -> None:
        if self._syncing_checks:
            return
        self._syncing_checks = True
        try:
            if group_cb.get_inconsistent():
                group_cb.set_inconsistent(False)
                group_cb.set_active(True)
            state = group_cb.get_active()
            _group, children = self.group_map[prof_id]
            for cb in children:
                cb.set_active(state)
        finally:
            self._syncing_checks = False
        self.update_selection_summary()

    def _on_subgroup_toggled(self, _cb: Gtk.CheckButton, prof_id: str) -> None:
        if self._syncing_checks:
            return
        self._syncing_checks = True
        try:
            group_cb, children = self.group_map[prof_id]
            active_count = sum(1 for child in children if child.get_active())
            if active_count == 0:
                group_cb.set_inconsistent(False)
                group_cb.set_active(False)
            elif active_count == len(children):
                group_cb.set_inconsistent(False)
                group_cb.set_active(True)
            else:
                group_cb.set_inconsistent(True)
        finally:
            self._syncing_checks = False
        self.update_selection_summary()

    def _select_all_profiles(self, _button) -> None:
        self._syncing_checks = True
        try:
            for group_cb, children in self.group_map.values():
                group_cb.set_inconsistent(False)
                group_cb.set_active(True)
                for cb in children:
                    cb.set_active(True)
        finally:
            self._syncing_checks = False
        self.update_selection_summary()

    def _clear_profiles(self, _button) -> None:
        self._syncing_checks = True
        try:
            for group_cb, children in self.group_map.values():
                group_cb.set_inconsistent(False)
                group_cb.set_active(False)
                for cb in children:
                    cb.set_active(False)
        finally:
            self._syncing_checks = False
        self.update_selection_summary()

    def selected_items(self) -> tuple[list[str], list[tuple[str, str]]]:
        bundles = []
        pkg_pairs = []
        seen = set()
        for prof_id, sub_name, pkgs, cb, _group in self.sub_checks:
            if cb.get_active():
                bundles.append(f"{prof_id}:{sub_name}")
                for pkg in pkgs:
                    if pkg not in seen:
                        seen.add(pkg)
                        pkg_pairs.append((prof_id, pkg))
        return bundles, pkg_pairs

    def update_selection_summary(self) -> None:
        bundles, pkg_pairs = self.selected_items()
        if not pkg_pairs:
            self.bundle_summary.set_text("No packages selected")
        else:
            self.bundle_summary.set_text(f"{len(bundles)} profiles - {len(pkg_pairs)} packages")
        if self._current_page == "review" and self.review_values:
            self._refresh_review()

    def _refresh_review(self) -> None:
        if not self.review_values:
            return
        bundles, pkg_pairs = self.selected_items()
        scheme = "Dark" if self.scheme_selected == "dark" else "Light"
        accent = self.accent_selected.title()
        win_buttons = "Min/Max/Close" if self.winbtns_seg.get_selected() == "full" else "Close only"
        display = f"{self.scale_seg.get_selected()}x - {self.clock_seg.get_selected()} - {win_buttons}"
        layout_index = self.layout_dd.get_selected()
        if layout_index < 0 or layout_index >= len(KEYBOARD_LAYOUTS):
            layout_index = 0
        self.review_values["device"].set_text(self.nick_entry.get_text() or "myelinos")
        self.review_values["account"].set_text(self.username_entry.get_text() or "Not set")
        if self.selected_disk is None:
            self.review_values["disk"].set_text("Not selected")
        else:
            fs_sel = (self.fs_seg.get_selected() or "btrfs").upper()
            self.review_values["disk"].set_text(
                f"{self.selected_disk.path} ({fs_sel}) - {human_bytes(self.selected_disk.size)} ({self.selected_disk.model})"
            )
        self.review_values["theme"].set_text(scheme)
        self.review_values["accent"].set_text(accent)
        self.review_values["display"].set_text(display)
        self.review_values["keyboard"].set_text(KEYBOARD_LAYOUTS[layout_index][1])
        self.review_values["tier"].set_text(self.tier_selected)
        self.review_values["telemetry"].set_text("Disabled" if self.telemetry_off.get_active() else "Enabled")
        self.review_values["location"].set_text("Off" if self.location_off.get_active() else "On")
        self.review_values["snapshots"].set_text("Daily" if self.snapshots.get_active() else "Off")
        self.review_values["profiles"].set_text(", ".join(bundles) if bundles else "None")
        self.review_values["packages"].set_text(f"{len(pkg_pairs)} package(s)")
        self.review_values["source"].set_text(
            "Online downloads during install" if self.online_install else "Offline - medium only"
        )
        self.review_values["shell"].set_text(self.shell_seg.get_selected() or "/bin/bash")
        self.review_values["power"].set_text(self.power_seg.get_selected() or "balanced")
        git_bits = [value for value in (self.git_name_entry.get_text(), self.git_email_entry.get_text()) if value]
        self.review_values["git"].set_text(" - ".join(git_bits) if git_bits else "Not set")
        extras = []
        if self.flatpak.get_active():
            extras.append("Flathub")
        if self.ssh_agent.get_active():
            extras.append("SSH agent")
        self.review_values["extras"].set_text(", ".join(extras) if extras else "None")

    # -- install ----------------------------------------------------------

    def _build_plan(self) -> ApplyPlan:
        bundles, pkg_pairs = self.selected_items()
        layout_index = self.layout_dd.get_selected()
        if layout_index < 0 or layout_index >= len(KEYBOARD_LAYOUTS):
            layout_index = 0
        tz_idx = self.tz_dd.get_selected()
        if tz_idx < 0 or tz_idx >= len(TIMEZONES):
            tz_idx = 0
        loc_idx = self.locale_dd.get_selected()
        if loc_idx < 0 or loc_idx >= len(LOCALES):
            loc_idx = 0
        return ApplyPlan(
            nickname=self.nick_entry.get_text(),
            disk=self.selected_disk.path if self.selected_disk else "",
            root_fs=self.fs_seg.get_selected() or "btrfs",
            root_part=getattr(self, "custom_root_part", ""),
            esp_part=getattr(self, "custom_esp_part", ""),
            home_part=getattr(self, "custom_home_part", ""),
            format_root=getattr(self, "custom_format_root", True),
            timezone=TIMEZONES[tz_idx],
            locale=LOCALES[loc_idx][0],
            username=self.username_entry.get_text(),
            user_password=self.password_entry.get_text(),
            root_password=(
                self.password_entry.get_text()
                if self.same_root_pw.get_active()
                else self.root_password_entry.get_text()
            ),
            bundles=bundles,
            pkg_pairs=pkg_pairs,
            online=self.online_install,
            scheme="prefer-dark" if self.scheme_selected == "dark" else "default",
            accent=self.accent_selected,
            win_layout=":minimize,maximize,close" if self.winbtns_seg.get_selected() == "full" else ":close",
            scale=self.scale_seg.get_selected() or "1.0",
            clock=self.clock_seg.get_selected() or "24h",
            night_light=self.night_light.get_active(),
            hot_corners=self.hot_corners.get_active(),
            telemetry_off=self.telemetry_off.get_active(),
            location_off=self.location_off.get_active(),
            snapshots=self.snapshots.get_active(),
            launch_security=self.launch_security.get_active(),
            git_name=self.git_name_entry.get_text(),
            git_email=self.git_email_entry.get_text(),
            power=self.power_seg.get_selected() or "balanced",
            tier=self.tier_selected,
            flatpak=self.flatpak.get_active(),
            ssh_agent=self.ssh_agent.get_active(),
            shell=self.shell_seg.get_selected() or "/bin/bash",
            input_layout=KEYBOARD_LAYOUTS[layout_index][0],
        )

    def on_apply(self, _button=None) -> None:
        if self.installing or not self._validate_inputs():
            return
        self._begin_install(self._build_plan())

    def _begin_install(self, plan: ApplyPlan) -> None:
        self.installing = True
        self.review_error.set_visible(False)
        self._current_step = len(STEPS) - 1
        self._current_page = "installing"
        self.stepper.set_current(self._current_step)
        self.step_pill.set_text("Installing")
        self.stack.set_visible_child_name("installing")
        self._update_footer()
        self.progress_panel.start()
        self.progress_panel.set_progress(0.0, "Preparing the installation...", "")
        self.carousel.start()
        self.log_drawer.clear()
        self.log_drawer.append_log("Starting the MyelinOS installation...", "muted")

        self._stage_index = 0
        self._stage_total = 0
        self._dl_overall = 0.0
        self._dl_started = time.monotonic()
        self._extract_total = 0
        self._extract_index = 0
        self._overall_fraction = 0.0

        def worker() -> None:
            try:
                Path("/run/myelin-installer-choices.json").write_text(
                    json.dumps(desktop_choices(plan), indent=2), encoding="utf-8"
                )
                if plan.pkg_pairs and plan.online:
                    Path("/run/myelin-installer-packages.txt").write_text(
                        "".join(f"{profile}\t{package}\n" for profile, package in plan.pkg_pairs),
                        encoding="utf-8",
                    )
            except OSError as exc:
                GLib.idle_add(self._append_log, f"Could not stage installer choices: {exc}", "error")
                GLib.idle_add(self._finish_apply, plan.bundles, False, False)
                return

            had_warnings = False
            GLib.idle_add(self._set_overall, 0.01, "Starting the installation...", "")
            proc = subprocess.Popen(
                backend_command(plan),
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                bufsize=1,
            )
            if proc.stdin is not None:
                try:
                    proc.stdin.write(f"{plan.user_password}\n{plan.root_password}\n")
                    proc.stdin.flush()
                except OSError:
                    pass
                try:
                    proc.stdin.close()
                except OSError:
                    pass
            if proc.stdout is not None:
                for raw_line in proc.stdout:
                    line = raw_line.strip()
                    if not line:
                        continue
                    event = parse_install_line(line)
                    if event.kind in ("sync", "install", "download", "stage", "extract", "extract_total"):
                        GLib.idle_add(self._apply_progress_event, event)
                    elif event.kind == "warn":
                        had_warnings = True
                        GLib.idle_add(self._append_log, event.text, "warn")
                        GLib.idle_add(self._bump_warning)
                    elif event.kind == "error":
                        had_warnings = True
                        GLib.idle_add(self._append_log, event.text, "error")
                        GLib.idle_add(self._bump_warning)
                    else:
                        GLib.idle_add(self._append_log, event.text, "info")
            rc = proc.wait()
            if rc in (126, 127) and os.geteuid() != 0:
                GLib.idle_add(self._finish_apply, plan.bundles, False, True)
                return
            if rc != 0:
                GLib.idle_add(self._append_log, f"The installation backend exited with status {rc}.", "error")
                GLib.idle_add(self._finish_apply, plan.bundles, False, False)
                return
            GLib.idle_add(self._finish_apply, plan.bundles, not had_warnings, False)

        threading.Thread(target=worker, daemon=True).start()

    STAGE_LABELS = {
        "CHECKINGTARGET": ("Checking the target disk...", 0.02),
        "PREPARINGDISK": ("Partitioning the disk...", 0.04),
        "FORMATTING": ("Creating filesystems...", 0.07),
        "INSTALLING": ("Copying the MyelinOS filesystem...", 0.10),
        "CONFIGURING": ("Configuring users and system files...", 0.82),
        "PACKAGES": ("Installing selected software...", 0.86),
        "BOOTLOADER": ("Installing the bootloader...", 0.95),
        "DONE": ("Installation complete", 1.0),
    }

    def _apply_progress_event(self, event: InstallEvent) -> bool:
        """Update the progress widgets for one installer event."""
        if event.kind == "stage":
            phase = event.text.split()[0] if event.text.split() else ""
            label, fraction = self.STAGE_LABELS.get(
                phase, (event.text.title(), self._overall_fraction)
            )
            self._overall_fraction = fraction
            self._set_overall(fraction, label, "")
        elif event.kind == "extract_total":
            self._extract_total = event.total
        elif event.kind == "extract":
            self._extract_index = event.index
            if self._extract_total:
                fraction = 0.10 + 0.68 * min(1.0, event.index / self._extract_total)
                counter = f"{event.index}/{self._extract_total} archive records"
            else:
                fraction = min(0.78, 0.10 + event.index * 0.0005)
                counter = f"{event.index} archive records"
            self._overall_fraction = fraction
            self._set_overall(fraction, "Copying the MyelinOS filesystem...", counter)
        elif event.kind == "sync":
            self._set_overall(0.87, "Syncing package repositories...", "")
        elif event.kind == "install":
            self._stage_index = event.index
            self._stage_total = event.total
            fraction = 0.86 + 0.06 * ((max(1, event.index) - 1) / max(1, event.total))
            self._overall_fraction = fraction
            self._set_overall(
                fraction,
                f"Installing {event.package}...",
                f"{event.index}/{event.total} packages",
            )
            self._set_download(self._dl_overall, f"Resolving {event.package}...", "")
        elif event.kind == "download":
            overall = compose_download_fraction(
                self._stage_index, self._stage_total, event.fraction
            )
            self._dl_overall = max(self._dl_overall, overall)
            elapsed = max(0.0, time.monotonic() - self._dl_started)
            eta = ""
            if self._dl_overall > 0.02 and elapsed > 2:
                eta = format_eta(elapsed * (1 - self._dl_overall) / self._dl_overall)
            label = event.text
            if event.total:
                label = f"{label} - package {event.index}/{event.total}"
            self._overall_fraction = max(self._overall_fraction, 0.86 + 0.09 * self._dl_overall)
            counter = f"{self._stage_index}/{self._stage_total} packages" if self._stage_total else ""
            self._set_overall(self._overall_fraction, f"Downloading {event.text}...", counter)
            self._set_download(self._dl_overall, label, eta)
        return GLib.SOURCE_REMOVE

    def _set_overall(self, fraction: float, phase: str, counter: str) -> bool:
        self.progress_panel.set_progress(fraction, phase, counter)
        return GLib.SOURCE_REMOVE

    def _set_download(self, fraction: float, text: str, eta: str = "") -> bool:
        self.progress_panel.set_download(fraction, text, eta)
        return GLib.SOURCE_REMOVE

    def _set_auth_waiting(self, waiting: bool) -> bool:
        self.progress_panel.set_auth_waiting(waiting)
        return GLib.SOURCE_REMOVE

    def _append_log(self, text: str, level: str = "info") -> bool:
        self.log_drawer.append_log(text, level)
        return GLib.SOURCE_REMOVE

    def _bump_warning(self) -> bool:
        self.log_drawer.bump_warning()
        return GLib.SOURCE_REMOVE

    def _finish_apply(self, bundles: list[str], ok: bool, allow_retry: bool = False) -> bool:
        self.installing = False
        self.progress_panel.set_auth_waiting(False)
        self.carousel.stop()
        if allow_retry:
            self.progress_panel.set_progress(0.0, "Authentication required", "")
            self._current_page = "review"
            self.stack.set_visible_child_name("review")
            self.stepper.set_current(len(STEPS) - 1)
            self.step_pill.set_text(f"Step {len(STEPS)} of {len(STEPS)}")
            self.review_error.set_text(
                "Administrator authentication failed or was cancelled. Press Install to try again."
            )
            self.review_error.set_visible(True)
            self._refresh_review()
            self._update_footer()
            return GLib.SOURCE_REMOVE

        self.progress_panel.finish(ok)
        self._show_ready(ok)
        return GLib.SOURCE_REMOVE

    def _show_ready(self, ok: bool) -> None:
        self.install_done = True
        self._allow_close = True
        self._current_step = len(STEPS) - 1
        self._current_page = "ready"
        self.stepper.set_current(self._current_step)
        self.step_pill.set_text("Complete")
        bundles, pkg_pairs = self.selected_items()
        self.ready_title.set_text("MyelinOS is ready" if ok else "MyelinOS is ready, with warnings")
        self.ready_packages.set_text(
            f"{len(pkg_pairs)} package(s) across {len(bundles)} profile(s) installed."
            if pkg_pairs
            else "No extra packages were selected."
        )
        self.ready_profiles.set_text(
            "Your choices were saved to the installed system and are applied on first boot."
        )
        if ok:
            self.ready_warning.set_visible(False)
        else:
            self.ready_warning.set_text(
                "Some steps reported warnings. Open the installation log to review them before rebooting."
            )
            self.ready_warning.set_visible(True)
        self.security_btn.set_visible(False)
        self.stack.set_visible_child_name("ready")
        self.completion.play()
        self._update_footer()

    def _open_security_center(self, _button=None) -> None:
        if Path("/usr/bin/myelin-security-center").exists():
            subprocess.Popen(["/usr/bin/myelin-security-center"], start_new_session=True)

    def _enter_desktop(self) -> None:
        self._release_session()
        for command in (
            ["/usr/bin/systemctl", "reboot"],
            ["/sbin/reboot"],
            ["/bin/reboot", "-f"],
            ["/bin/busybox", "reboot", "-f"],
            ["/sbin/poweroff"],
            ["/bin/poweroff", "-f"],
        ):
            if Path(command[0]).exists():
                subprocess.run(command, check=False)
                return

    def on_skip(self, _button=None) -> None:
        self._release_session()
        self.close()


# ---------------------------------------------------------------------------
# Application
# ---------------------------------------------------------------------------


def apply_dark_theme() -> None:
    settings = Gtk.Settings.get_default()
    if settings is not None:
        settings.set_property("gtk-application-prefer-dark-theme", True)
    register_icons()
    provider = Gtk.CssProvider()
    provider.load_from_string(build_css(T))
    display = Gdk.Display.get_default()
    if display is not None:
        Gtk.StyleContext.add_provider_for_display(display, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


def activate(app: Gtk.Application) -> None:
    apply_dark_theme()
    win = app.get_active_window()
    if win is None:
        win = InstallerWindow(app)
    win.present()


def main() -> int:
    # MYELIN_SETUP_SMOKE=1 is used by the headless UI smoke test; it quits
    # after the window has rendered.
    smoke = os.environ.get("MYELIN_SETUP_SMOKE") == "1"
    # A previous run may have crashed while the session was locked down.
    SessionLockdown().restore_stale()
    app = Gtk.Application(application_id=APP_ID)
    app.connect("activate", activate)
    if smoke:
        GLib.timeout_add(2500, app.quit)
    return app.run()


if __name__ == "__main__":
    raise SystemExit(main())
