"""Count the refreshes each picture of a running client stayed on screen (Windows).

The client's own frame times cannot tell a late frame from a skipped refresh,
and a window hidden behind another one is paced differently. This raises the
client's window without focusing it, checks that nothing covers it, and then
reads when and where the desktop changed. It never maps or stores a pixel.

usage: python scripts/screen_cadence.py PID SECONDS [REFRESH_HZ]
"""
import collections
import ctypes as C
from ctypes import wintypes as W
import sys
import time
import uuid

TOPMOST_WITHOUT_FOCUS = 0x13  # NOSIZE | NOMOVE | NOACTIVATE


def method(pointer, index, *arguments, result=None):
    table = C.cast(pointer, C.POINTER(C.c_void_p))[0]
    address = C.cast(table, C.POINTER(C.c_void_p))[index]
    call = C.WINFUNCTYPE(result or C.HRESULT, C.c_void_p, *arguments)(address)
    return lambda *values: call(pointer, *values)


def guid(text):
    return (C.c_byte * 16).from_buffer_copy(uuid.UUID(text).bytes_le)


def client_window(user, pid):
    """Raise the client's largest window and return its handle and rectangle."""
    found = []

    @C.WINFUNCTYPE(C.c_bool, W.HWND, W.LPARAM)
    def each(window, _):
        owner, box = W.DWORD(), W.RECT()
        user.GetWindowThreadProcessId(window, C.byref(owner))
        if owner.value == pid and user.IsWindowVisible(window):
            user.GetWindowRect(window, C.byref(box))
            area = (box.right - box.left) * (box.bottom - box.top)
            found.append((area, window, (box.left, box.top, box.right, box.bottom)))
        return True

    user.EnumWindows(each, 0)
    if not found:
        raise SystemExit("the client has no visible window")
    _, window, box = max(found)
    user.SetWindowPos(window, W.HWND(-1), 0, 0, 0, 0, TOPMOST_WITHOUT_FOCUS)
    time.sleep(1)
    middle = W.POINT((box[0] + box[2]) // 2, (box[1] + box[3]) // 2)
    if user.GetAncestor(user.WindowFromPoint(middle), 2) != window:
        raise SystemExit("another window covers the client, so its pacing means nothing")
    return box


class FrameInfo(C.Structure):
    _fields_ = [("present", C.c_int64), ("mouse", C.c_int64), ("frames", C.c_uint),
                ("coalesced", C.c_int), ("masked", C.c_int), ("x", C.c_int), ("y", C.c_int),
                ("visible", C.c_int), ("metadata", C.c_uint), ("shape", C.c_uint)]


def duplicate_desktop():
    factory = C.c_void_p()
    C.windll.dxgi.CreateDXGIFactory1(
        C.byref(guid("770aae78-f26f-4dba-a829-253c83d1b387")), C.byref(factory))
    # On a laptop the adapter that drives the screen need not be the one drawing.
    for index in range(8):
        adapter, output, device = C.c_void_p(), C.c_void_p(), C.c_void_p()
        try:
            method(factory, 12, C.c_uint, C.c_void_p)(index, C.byref(adapter))
        except OSError:
            break
        try:
            method(adapter, 7, C.c_uint, C.c_void_p)(0, C.byref(output))
        except OSError:
            continue
        if C.windll.d3d11.D3D11CreateDevice(adapter, 0, None, 0, None, 0, 7,
                                            C.byref(device), None, None):
            continue
        output1, duplication = C.c_void_p(), C.c_void_p()
        method(output, 0, C.c_void_p, C.c_void_p)(
            C.byref(guid("00cddea8-939b-4b83-a340-a685226666cc")), C.byref(output1))
        method(output1, 22, C.c_void_p, C.c_void_p)(device, C.byref(duplication))
        return duplication
    raise SystemExit("no adapter drives a screen")


def pictures(duplication, box, seconds):
    """Times, in milliseconds, at which most of the window was replaced."""
    ticks = C.c_int64()
    C.windll.kernel32.QueryPerformanceFrequency(C.byref(ticks))
    acquire = method(duplication, 8, C.c_uint, C.c_void_p, C.c_void_p)
    dirty = method(duplication, 9, C.c_uint, C.c_void_p, C.c_void_p)
    release = method(duplication, 14)
    area = (box[2] - box[0]) * (box[3] - box[1])
    changed, times, end = (W.RECT * 512)(), [], time.monotonic() + seconds
    while time.monotonic() < end:
        info, resource, size = FrameInfo(), C.c_void_p(), C.c_uint()
        try:
            acquire(250, C.byref(info), C.byref(resource))
        except OSError:
            continue
        covered = 0
        if info.present and info.metadata:
            dirty(C.sizeof(changed), changed, C.byref(size))
            for part in changed[:size.value // C.sizeof(W.RECT)]:
                wide = min(part.right, box[2]) - max(part.left, box[0])
                high = min(part.bottom, box[3]) - max(part.top, box[1])
                covered += max(wide, 0) * max(high, 0)
        if covered > area / 2:
            times.append(info.present * 1000 / ticks.value)
        method(resource, 2, result=C.c_ulong)()
        release()
    return times


def summarize(times, refresh_hz=60.0):
    """Refreshes each picture was held for, and the refreshes that repeated one."""
    gaps = [after - before for before, after in zip(times, times[1:])]
    if not gaps:
        raise SystemExit("the client's window never changed")
    held = collections.Counter(max(1, round(gap * refresh_hz / 1000)) for gap in gaps)
    return {
        "pictures_per_second": round(len(gaps) * 1000 / sum(gaps), 2),
        "refreshes_held": dict(sorted(held.items())),
        "refreshes_skipped": sum((refreshes - 1) * n for refreshes, n in held.items()),
        "longest_ms": round(max(gaps), 1),
    }


def main():
    pid, seconds = int(sys.argv[1]), float(sys.argv[2])
    refresh_hz = float(sys.argv[3]) if len(sys.argv) > 3 else 60.0
    user = C.windll.user32
    user.SetProcessDPIAware()
    user.SetWindowPos.argtypes = [W.HWND, W.HWND] + [C.c_int] * 4 + [C.c_uint]
    user.WindowFromPoint.argtypes = [W.POINT]
    user.WindowFromPoint.restype = user.GetAncestor.restype = W.HWND
    user.GetAncestor.argtypes = [W.HWND, C.c_uint]
    box = client_window(user, pid)
    print(summarize(pictures(duplicate_desktop(), box, seconds), refresh_hz))


if __name__ == "__main__":
    main()
