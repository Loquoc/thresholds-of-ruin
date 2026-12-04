"""Run the versioned performance trace through real, disclosed-state clients.

Pacing, snapshots, and optional progress annotations are outside action timing.
All child processes and fresh saves belong to this invocation.
"""
import argparse
import functools
import io
import json
import os
from pathlib import Path
import queue
import subprocess
import threading
import time
import uuid
from client_performance_report import validate_presentation_profile
from headless_frames import HeadlessFrames

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "crates/server/fixtures/performance-v2.json"


def same_disclosed_state(actual, expected):
    """Compare every payload field, excluding attachment-local picture identity."""
    if not isinstance(actual, dict) or not isinstance(expected, dict):
        return False
    def payload(state):
        return {key: value for key, value in state.items()
                if key not in ("snapshot", "revision")}
    return payload(actual) == payload(expected)


def same_spectator_state(actual, expected_player):
    """Compare spectator output to the owner picture, enforcing exact redaction.

    Only the two observer-owned item fields differ. Legacy public names, class,
    identified flags, quantities, affordances, and every other field stay exact.
    Project the expected picture, never normalize away a leak in actual output.
    """
    if not isinstance(expected_player, dict):
        return False
    observation = expected_player.get("observation")
    if not isinstance(observation, dict):
        return False

    def public_item(item):
        if not isinstance(item, dict) or not {"identity", "knowledge"} <= item.keys():
            return None
        return {**item, "identity": "item.unknown", "knowledge": {
            "buc": "item.buc.unknown",
            "enchantments": {"hit": None, "damage": None, "armor": None, "potency": None},
            "condition": {"corrosion": None, "armor_deterioration": None, "protected": None},
        }}

    projected = dict(observation)
    for collection in ("inventory", "ground_items"):
        if collection not in observation:
            continue
        rows = observation[collection]
        if not isinstance(rows, list):
            return False
        projected[collection] = []
        for row in rows:
            if not isinstance(row, dict):
                return False
            item = public_item(row.get("item") if collection == "ground_items" else row)
            if item is None:
                return False
            projected[collection].append({**row, "item": item} if collection == "ground_items" else item)
    return same_disclosed_state(actual, {**expected_player, "observation": projected})


def presented_action(frame, expected, action):
    """Pictures verify visual actions; causal-only Wait is shown by ordered history."""
    actual = frame.get("state")
    if action["type"] != "wait":
        return same_spectator_state(actual, expected["state"])
    if (not isinstance(actual, dict) or not frame.get("history")
            or frame["history"][-1] != expected["history"][-1]):
        return False
    # A Wait receipt advances causal time without requiring another picture.
    # Require every other disclosed field exactly; do not hide a visual change.
    old = actual["observation"]
    new = expected["state"]["observation"]
    if int(old["tick"]) > int(new["tick"]):
        return False
    comparable = {**actual, "observation": {**old, "tick": new["tick"]}}
    return same_spectator_state(comparable, expected["state"])


@functools.lru_cache(maxsize=1)
def _host_clock_offset():
    """Calibrate once; no DLL lookup or wall-clock call on each output line."""
    if os.name == "nt":
        import ctypes
        value = ctypes.c_ulonglong()
        precise_clock = ctypes.windll.kernel32.GetSystemTimePreciseAsFileTime
        before = time.perf_counter_ns()
        precise_clock(ctypes.byref(value))
        after = time.perf_counter_ns()
        unix_ns = (value.value - 116444736000000000) * 100
    else:
        before = time.perf_counter_ns()
        unix_ns = time.time_ns()
        after = time.perf_counter_ns()
    return unix_ns - (before + after)//2


def wall_time_ns(counter=None):
    # Correlation timestamps follow the same monotonic boundaries as durations.
    offset = _host_clock_offset()
    return offset + (time.perf_counter_ns() if counter is None else round(counter*1e9))


class WindowClosed(RuntimeError):
    pass


class DiagnosticLog:
    """Opt-in capped retention: no disk writes until close; overflow fails the run."""
    def __init__(self, path, deferred=False, limit=512 * 1024 * 1024):
        self.file = path.open("w", encoding="utf-8")
        self.buffer = io.StringIO() if deferred else None
        self.limit = limit
        self.size = 0

    def write(self, text):
        if self.buffer is None:
            self.file.write(text)
        else:
            size = len(text.encode("utf-8"))
            if self.size + size > self.limit:
                raise RuntimeError("Deferred diagnostic log cap exceeded; retained prefix is incomplete")
            self.buffer.write(text)
            self.size += size

    def flush(self):
        if self.buffer is None:
            self.file.flush()

    def close(self):
        if self.buffer is not None:
            self.buffer.seek(0)
            while chunk := self.buffer.read(1024 * 1024):
                self.file.write(chunk)
            self.buffer.close()
        self.file.close()


class JsonProcess:
    def __init__(self, binary, args, env, directory, name, visible=False):
        self.name = name
        self.stopped = False
        self.ack_line_received = None
        self.last_line_received = None
        self.ack_request_id = None
        self.last_reader_work_ms = 0
        self.last_queue_delay_ms = 0
        self.last_frame_profiles = []
        self.lines = queue.Queue()
        self.frames = HeadlessFrames()
        deferred = env.get("TOR_DRIVER_DEFER_LOGS") == "1"
        self.reader_error = None
        self.stderr = DiagnosticLog(directory / (name + ".stderr.log"), deferred, 16 * 1024 * 1024)
        self.log = DiagnosticLog(directory / (name + ".stdout.jsonl"), deferred)
        self.child = subprocess.Popen([str(binary), *map(str, args)], cwd=ROOT, env=env,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE if deferred or env.get("TOR_TIMING_DIAGNOSTICS") else self.stderr.file,
            text=True, encoding="utf-8", bufsize=1,
            creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" and not visible else 0)
        self.stderr_reader = None
        if self.child.stderr is not None:
            self.stderr_reader = threading.Thread(target=self._read_stderr, daemon=True)
            self.stderr_reader.start()
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read_stderr(self):
        try:
            for line in self.child.stderr:
                self.stderr.write(line)
        except Exception as error:
            self.reader_error = error
            self.lines.put(({"type": "fatal", "error": str(error)}, time.perf_counter()))

    def _read(self):
        try:
            for line in self.child.stdout:
                received = time.perf_counter()
                wall_received = wall_time_ns(received)
                self.log.write(line)
                self.log.flush()
                if self.stopped and not line.endswith("\n"):
                    # Killing the child can cut its final line short; the
                    # retained log keeps the fragment, but it isn't a frame.
                    break
                value = self.frames.restore(json.loads(line))
                self.lines.put((value, received, (time.perf_counter()-received)*1000, wall_received))
        except Exception as error:
            self.reader_error = error
            self.lines.put(({"type": "fatal", "error": str(error)}, time.perf_counter()))
        finally:
            self.lines.put((None, time.perf_counter()))

    def until(self, predicate, seconds=30):
        deadline = time.monotonic() + seconds
        self.last_frame_profiles = []

        def check_deadline():
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("Client readiness/presentation deadline; see retained logs")
            return remaining

        while True:
            remaining = check_deadline()
            try:
                item = self.lines.get(timeout=remaining)
                check_deadline()
                value, received = item[:2]
                self.last_reader_work_ms = item[2] if len(item) >= 3 else 0
                self.last_line_unix_ns = item[3] if len(item) >= 4 else None
                self.last_queue_delay_ms = max(0., (time.perf_counter()-received)*1000 - self.last_reader_work_ms)
                if value and value.get("profile"):
                    self.last_frame_profiles.append(value["profile"])
            except queue.Empty:
                raise RuntimeError("Client readiness/presentation deadline; see retained logs") from None
            if value is None:
                if self.name == "ascii" and self.child.wait(timeout=2) == 0:
                    raise WindowClosed("Spectator window closed")
                raise RuntimeError("Owned process exited; see retained logs")
            if value.get("type") == "fatal":
                raise RuntimeError(value["error"])
            self.last_line_received = received
            matched = predicate(value)
            check_deadline()
            if matched:
                return value, received

    def send(self, value, *, wait_for_completion=False):
        """Return first execution by default; optionally await a matching outcome.

        Completion mode is for workloads that can advance without another driver
        command. Multi-controller workloads must keep driving the other actors.
        Timings use reader-arrival boundaries, separate from legacy ack consumption.
        """
        encoded = json.dumps(value) + "\n"
        started = time.perf_counter()
        self.child.stdin.write(encoded)
        self.child.stdin.flush()
        acknowledgement = None
        admission = None
        self.action_timing = None
        self.ack_line_received = None
        self.ack_line_unix_ns = None
        self.ack_request_id = None
        def ready(value):
            nonlocal acknowledgement, admission
            if (value.get("message") or {}).get("type") == "ack":
                acknowledgement = time.perf_counter()
                self.ack_line_received = self.last_line_received
                self.ack_line_unix_ns = self.last_line_unix_ns
                self.ack_request_id = value["message"]["request_id"] if "request_id" in value["message"] else None
                receipt = value["message"].get("receipt") or {}
                if receipt.get("type") == "admitted" and receipt.get("phase") == "queued":
                    admission = receipt
            return value.get("type") == "ready"
        frame, received = self.until(ready)
        if admission is not None and not frame.get("error"):
            phases = {"started", "resolved", "failed", "cancelled", "suspended"}
            def executed(value):
                message = value.get("message") or {}
                body = (message.get("update") or {}).get("body") or {}
                status = body.get("status") or {}
                return (message.get("type") == "update" and body.get("type") == "intention"
                        and all(status.get(key) == admission[key]
                                for key in ("intention", "actor", "branch"))
                        and status.get("phase") in phases)
            frame, received = self.until(executed)
            execution_received = received
            phase = frame["message"]["update"]["body"]["status"]["phase"]
            self.action_timing = {
                "version": 1, **{key: admission[key] for key in ("intention", "actor", "branch")},
                "outcome": None,
                "request_to_admission_ms": (self.ack_line_received-started)*1000,
                "request_to_execution_ms": (execution_received-started)*1000,
                "request_to_outcome_ms": None, "request_to_context_ms": None}
            if wait_for_completion and phase == "started":
                phases.remove("started")
                frame, received = self.until(executed)
                phase = frame["message"]["update"]["body"]["status"]["phase"]
            if phase != "started":
                self.action_timing["outcome"] = phase
                self.action_timing["request_to_outcome_ms"] = (received-started)*1000
                # Simulation publishes lifecycle effects before the resulting
                # permission update. Return a current context for the next command.
                revision = int(frame["readiness"]["revision"])
                frame, received = self.until(
                    lambda value: int(value["readiness"]["revision"]) > revision)
                self.action_timing["request_to_context_ms"] = (received-started)*1000
        return frame, started, acknowledgement, received

    def observe(self):
        """Demand a fresh picture without resetting stream or action timing evidence."""
        self.child.stdin.write(json.dumps({"type":"request", "request":{"type":"observe"}}) + "\n")
        self.child.stdin.flush()
        frame, received = self.until(lambda value: value.get("type") == "ready")
        if frame.get("error"):
            raise RuntimeError(frame["error"])
        return frame, received

    def snapshot(self):
        frame, *_ = self.send({"type":"request", "request":{"type":"snapshot"}})
        if frame["error"]:
            raise RuntimeError(frame["error"])
        return frame

    def stop(self):
        if self.stopped:
            return
        self.stopped = True
        if self.child.poll() is None:
            self.child.kill()
        self.child.wait(timeout=10)
        self.reader.join(timeout=10)
        if self.stderr_reader is not None:
            self.stderr_reader.join(timeout=10)
            self.child.stderr.close()
        self.child.stdin.close()
        self.child.stdout.close()
        self.stderr.close()
        self.log.close()
        if self.reader_error is not None:
            raise RuntimeError(str(self.reader_error))


def stop_all(processes, output, result):
    """Attempt every owned cleanup even if one diagnostic reader failed."""
    errors = []
    for process in reversed(processes):
        try:
            process.stop()
        except Exception as error:
            errors.append(f"{process.name}: {error}")
    if errors:
        result["diagnostics_error"] = errors
        # A result written before cleanup must not look like complete evidence.
        result_path = output / "result.json"
        if result_path.exists():
            result_path.replace(output / "rejected-result.json")
        (output / "failure.json").write_text(json.dumps({"error":errors,"partial_result":result}))
        raise RuntimeError("Owned process cleanup/diagnostics failed: " + "; ".join(errors))


def resolve(step, frame):
    assert frame["state"]["observation"]["ready"], "Actor must be scheduled"
    action = step["action"]
    if action["type"] != "door":
        return action.copy()
    doors = {c["door"]["id"] for c in frame["state"]["observation"]["visible_cells"]
        if c.get("door") and c["door"]["reachable"] and c["door"]["open"] != action["open"]}
    assert len(doors) == 1, "Expected one disclosed reachable door"
    return {"type":"set_door", "door":doors.pop(), "open":action["open"]}


def verify(step, action, before, after):
    if step["expected"] == "blocked":
        assert after["error"] and "InvalidAction" in after["error"], after.get("error")
        assert before["state"] == after["state"], "Blocked action advanced state"
        return
    assert after["error"] is None, (step["label"], after["error"])
    assert before["branch"] == after["branch"]
    old, new = before["state"]["observation"], after["state"]["observation"]
    center = lambda s: next(c["key"] for c in s["visible_cells"] if c["position"] == {"x":0,"y":0,"z":0})
    if action["type"] == "move":
        assert center(old) != center(new), "Successful move must displace actor"
        delta = {"north":(0,-1,0),"east":(1,0,0),"south":(0,1,0),"west":(-1,0,0),
            "north_east":(1,-1,0),"south_east":(1,1,0),"south_west":(-1,1,0),"north_west":(-1,-1,0),
            "up":(0,0,1),"down":(0,0,-1)}[action["direction"]]
        target = next(c for c in old["visible_cells"] if c["position"] == dict(zip(("x","y","z"),delta)))
        assert target["key"] == center(new), "Move did not reach disclosed destination"
    elif action["type"] == "wait":
        assert old["visible_cells"] == new["visible_cells"]
    else:
        assert any(c.get("door") and c["door"]["id"] == action["door"] and c["door"]["open"] == action["open"]
            for c in new["visible_cells"])
        assert old["visible_cells"] != new["visible_cells"]
    assert after["history"][-1]["content"]["event"]["type"] == step["expected"]


def run_demo(bin_dir, output, *, regions=256, actors=1, cycles=3, pace=0.25, stay_open=False, capture=True, correlate=False, defer_logs=False):
    bin_dir, output = Path(bin_dir).resolve(), Path(output).resolve()
    output.mkdir(parents=True, exist_ok=False)
    spec = json.loads(SPEC.read_text(encoding="utf-8"))
    assert 1 <= regions <= 256 and 1 <= actors <= 8 and cycles > 0 and pace >= 0
    suffix = ".exe" if os.name == "nt" else ""
    env = {k:v for k,v in os.environ.items() if k not in ("TOR_SERVER_TOKEN","TOR_SPECTATOR_TOKEN","TOR_WIZARD_TOKEN")}
    env.pop("TOR_DRIVER_DEFER_LOGS", None)
    if defer_logs:
        env["TOR_DRIVER_DEFER_LOGS"] = "1"
    if correlate:
        env["TOR_TIMING_DIAGNOSTICS"] = "1"
    player, spectator_token = uuid.uuid4().hex, uuid.uuid4().hex
    processes = []
    def launch(name, args, token, label, visible=False, extra=None):
        process = JsonProcess(bin_dir/(name+suffix), args, {**env,"TOR_SERVER_TOKEN":token,**(extra or {})}, output, label, visible)
        processes.append(process)
        return process
    result = {"trace_version":spec["version"],"seed":spec["seed"],"regions":regions,"actors":actors,
        "cycles":0,"pace_seconds":pace,"capture":capture,"diagnostics_version":1,"correlate":correlate,"defer_logs":defer_logs,"samples":[]}
    clients = {}
    try:
        server = launch("tor-server", ["--listen","127.0.0.1:0","--seed",spec["seed"],"--regions",regions,
            "--actors",actors,"--save",output/"game.json"], player, "server", extra={"TOR_SPECTATOR_TOKEN":spectator_token})
        ready, _ = server.until(lambda f:"address" in f)
        address = ready["address"]
        spectator = launch("tor-client-ascii", ["--connect",address,"--report-frames",*(["--capture",output/"last-frame.ppm"] if capture else [])],
            spectator_token,"ascii",visible=True)
        initial, _ = spectator.until(lambda f:f.get("state") is not None and not f.get("busy"))
        assert initial["role"] == "spectator" and not initial["has_control"]
        result.update(spectator_role=initial["role"],initial_revision=int(initial["state"]["revision"]))
        # Presented spectator frame is confirmed before creating the player driver.
        for actor in range(1,actors+1):
            client = launch("tor-client-headless",["--connect",address,"--actor",actor],player,f"actor-{actor}")
            state, _ = client.until(lambda f:f.get("type") == "ready")
            assert state["error"] is None and state["has_control"]
            clients[actor] = client
        result["client_memory_start"] = len(clients[1].snapshot()["memory"])
        (output/"processes.json").write_text(json.dumps({"server":server.child.pid,"ascii":spectator.child.pid,
            "drivers":[c.child.pid for c in clients.values()]}),encoding="utf-8")
        secondary = 0
        def perform(actor, step, cycle, index):
            if spectator.child.poll() is not None:
                if spectator.child.returncode == 0:
                    raise WindowClosed("Spectator window closed")
                raise RuntimeError("Spectator failed; see retained logs")
            before = clients[actor].snapshot()
            action = resolve(step,before)
            if pace and actor == 1:
                # Disclosed progress text appears in ASCII's history panel. These
                # demo-only annotations are outside the measured action boundary.
                progress = {"type":"command","context": before["input_context"], "branch":before["branch"],"command":{"type":"annotate",
                    "anchor":{"type":"state","snapshot":before["state"]["snapshot"]},
                    "text":f"Phase A | cycle {cycle+1}/{cycles} | step {index+1}: {step['label']}",
                    "source":"frontend","audience":"actor","category":"note"}}
                annotated, *_ = clients[actor].send({"type":"request","request":progress})
                assert annotated["error"] is None
                before = annotated
            input_unix_ns = wall_time_ns()
            after, start, ack, received = clients[actor].send({"type":"act","action":action})
            # Preserve the causal Ready/ack measurement; visual verification is
            # a distinct explicit demand and never another simulation action.
            ready_reader_work_ms = clients[actor].last_reader_work_ms
            ready_queue_delay_ms = clients[actor].last_queue_delay_ms
            observed = None
            if step["expected"] != "blocked":
                after, observed = clients[actor].observe()
            verify(step,action,before,after)
            sample = {"cycle":cycle,"step":index,"actor":actor,"label":step["label"],"expected":step["expected"],"action":action,
                "request_to_ack_ms":None if ack is None else (ack-start)*1000,
                "request_to_ack_line_ms":None if clients[actor].ack_line_received is None else (clients[actor].ack_line_received-start)*1000,
                "request_to_ready_ms":(received-start)*1000,"request_to_presentation_ms":None}
            if observed is not None:
                sample["request_to_observation_ms"] = (observed-start)*1000
            if step["expected"] != "blocked":
                assert ack is not None, "Accepted action missing acknowledgement"
                if actor == 1:
                    frame, shown = spectator.until(lambda f:presented_action(f, after, action))
                    assert frame["role"] == "spectator" and not frame["has_control"]
                    sample["request_to_presentation_ms"] = (shown-start)*1000
                    if "profile" in frame:
                        validate_presentation_profile(frame["profile"])
                        sample["presentation_profile"] = frame["profile"]
                    result["presented_revision"] = int(frame["state"]["revision"])
            if correlate:
                sample["request_id"] = clients[actor].ack_request_id
                sample["input_unix_ns"] = input_unix_ns
                sample["ack_line_unix_ns"] = clients[actor].ack_line_unix_ns
                sample["ready_reader_work_ms"] = ready_reader_work_ms
                sample["ready_queue_delay_ms"] = ready_queue_delay_ms
            result["samples"].append(sample)
            with (output/"samples.jsonl").open("a",encoding="utf-8") as stream:
                stream.write(json.dumps(sample)+"\n")
            if pace:
                time.sleep(pace)
        def scheduled(step, cycle, index):
            nonlocal secondary
            while not clients[1].snapshot()["state"]["observation"]["ready"]:
                for actor in range(2,actors+1):
                    if clients[actor].snapshot()["state"]["observation"]["ready"]:
                        if actor == 2:
                            other = spec["secondary"][secondary % len(spec["secondary"])]
                            secondary += 1
                        else:
                            other = {"label":"wait_same_region","expected":"waited","action":{"type":"wait"}}
                        perform(actor,other,cycle,index)
                        break
                else:
                    raise AssertionError("No disclosed ready actor")
            perform(1,step,cycle,index)
        region = 1
        for cycle in range(cycles):
            for index, step in enumerate(spec["steps"]):
                if step.get("min_regions",1) <= (regions if region < regions else 1):
                    scheduled(step,cycle,index)
            result["cycles"] += 1
            if region < regions and cycle+1 < cycles:
                for index, step in enumerate(spec["traversal"]):
                    scheduled(step,cycle,index)
                region += 1
        result["client_memory_end"] = len(clients[1].snapshot()["memory"])
        # Durability barrier is outside action timing; ordinary acks are in-memory.
        saved, *_ = clients[1].send({"type":"request","request":{"type":"save"}})
        assert saved["error"] is None, saved["error"]
        (output/"result.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
        if stay_open:
            spectator.child.wait()
        return result
    except WindowClosed:
        if 1 in clients:
            saved, *_ = clients[1].send({"type":"request","request":{"type":"save"}})
            if saved["error"]:
                raise RuntimeError(saved["error"])
        result["cancelled"] = True
        (output/"result.json").write_text(json.dumps(result,indent=2),encoding="utf-8")
        return result
    except BaseException as error:
        (output/"failure.json").write_text(json.dumps({"error":str(error),"partial_result":result}),encoding="utf-8")
        raise
    finally:
        stop_all(processes, output, result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir",type=Path,default=ROOT/"target/debug")
    parser.add_argument("--output",type=Path)
    parser.add_argument("--regions",type=int,default=256)
    parser.add_argument("--actors",type=int,default=1)
    parser.add_argument("--cycles",type=int,default=3)
    parser.add_argument("--pace-ms",type=float,default=250)
    parser.add_argument("--stay-open",action="store_true")
    parser.add_argument("--no-capture",action="store_true")
    parser.add_argument("--correlate",action="store_true")
    parser.add_argument("--defer-logs",action="store_true")
    args = parser.parse_args()
    output = args.output or ROOT/"saves/playtests"/("regions-256-"+uuid.uuid4().hex)
    print(f"Performance demo logs and fresh save: {output}",flush=True)
    result = run_demo(args.bin_dir,output,regions=args.regions,actors=args.actors,cycles=args.cycles,
        pace=args.pace_ms/1000,stay_open=args.stay_open,capture=not args.no_capture,correlate=args.correlate,defer_logs=args.defer_logs)
    print(f"Verified {result['cycles']} complete cycles.")


if __name__ == "__main__":
    main()
