"""Time a fresh Windows process until a matching visible, responsive window.

Run once per sample. This script never closes the application. The optional
--window-exe selects the GUI executable when a launcher starts a child JVM.
"""
import argparse
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import subprocess
import time

u = c.windll.user32
k = c.windll.kernel32
k.OpenProcess.restype = w.HANDLE
u.SendMessageTimeoutW.restype = c.c_ssize_t
u.SetProcessDPIAware()


def matching_windows(image, prefix):
    matches = []

    @c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def inspect(hwnd, _):
        if not u.IsWindowVisible(hwnd) or u.IsIconic(hwnd):
            return True
        title = c.create_unicode_buffer(256)
        u.GetWindowTextW(hwnd, title, len(title))
        if not title.value.casefold().startswith(prefix.casefold()):
            return True
        pid = w.DWORD()
        u.GetWindowThreadProcessId(hwnd, c.byref(pid))
        handle = w.HANDLE(k.OpenProcess(0x1000, False, pid))
        if not handle:
            return True
        try:
            buf = c.create_unicode_buffer(32768)
            length = w.DWORD(len(buf))
            if not k.QueryFullProcessImageNameW(handle, 0, buf, c.byref(length)) or Path(buf.value) != image:
                return True
        finally:
            k.CloseHandle(handle)
        rect = w.RECT()
        u.GetClientRect(hwnd, c.byref(rect))
        if rect.right >= 300 and rect.bottom >= 200 and u.SendMessageTimeoutW(hwnd, 0, 0, 0, 2, 50, None):
            matches.append((pid.value, hwnd))
        return True

    u.EnumWindows(inspect, 0)
    return matches


def measure(exe, image, prefix, env=None):
    if matching_windows(image, prefix):
        raise RuntimeError("Close the existing test window first")
    start = time.perf_counter()
    launcher = subprocess.Popen([str(exe)], cwd=exe.parent, env=env)
    while time.perf_counter() - start < 40:
        windows = matching_windows(image, prefix)
        if windows:
            return round((time.perf_counter()-start)*1000, 3), launcher, windows[0]
        time.sleep(0.005)
    raise TimeoutError("No matching visible window")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--title", required=True)
    parser.add_argument("--window-exe", type=Path)
    args = parser.parse_args()
    elapsed, _, _ = measure(args.exe.resolve(), (args.window_exe or args.exe).resolve(), args.title)
    print(f"{elapsed} ms")
