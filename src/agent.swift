// STAR/MESSAGES agent for the Mac. starmessages compiles and installs it.
//
//   agent watch   Stream a line each time chat.db changes, so the client
//                 refreshes when something happens instead of polling. Runs
//                 over the client's SSH session and exits when it closes.
//   agent awake   Keep the Mac from idle-sleeping while it is on power, so
//                 it stays reachable. Runs as a launchd agent; on battery it
//                 lets the Mac sleep as usual.
//
// It only reads: chat.db is opened read-only and nothing on the Mac changes
// except the power assertion, which macOS drops when the process ends.
import Foundation
import IOKit.ps
import IOKit.pwr_mgt
import SQLite3

setvbuf(stdout, nil, _IOLBF, 0)
signal(SIGPIPE, SIG_DFL)

func say(_ line: String) {
    print(line)
    fflush(stdout)
}

// MARK: watch

final class Watcher {
    let dir = NSHomeDirectory() + "/Library/Messages"
    let queue = DispatchQueue(label: "watch")
    var sources: [String: DispatchSourceFileSystemObject] = [:]
    var timer: DispatchSourceTimer?
    var db: OpaquePointer?
    var last = ""
    var pending = false

    func start() {
        // The directory sees the WAL appear, vanish or be replaced; the files
        // see every write to them.
        for name in ["", "chat.db", "chat.db-wal"] { watch(name) }
        // A safety net for anything the file events miss, and a heartbeat so
        // the client knows the stream is alive.
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 20, repeating: 20)
        timer.setEventHandler { [weak self] in
            self?.check(heartbeat: true)
        }
        timer.resume()
        self.timer = timer
        queue.async { self.check(heartbeat: false) }
    }

    func watch(_ name: String) {
        let path = name.isEmpty ? dir : dir + "/" + name
        if let old = sources[name] { old.cancel(); sources[name] = nil }
        let fd = open(path, O_EVTONLY)
        guard fd >= 0 else { return }
        let source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: fd, eventMask: [.write, .extend, .delete, .rename, .attrib], queue: queue)
        source.setEventHandler { [weak self, weak source] in
            guard let self = self, let source = source else { return }
            if !source.data.intersection([.delete, .rename]).isEmpty {
                // Replaced: follow the new file once it exists.
                self.queue.asyncAfter(deadline: .now() + 0.2) { self.watch(name) }
            }
            if name.isEmpty {
                // Something in the folder changed: pick up a new WAL file.
                if self.sources["chat.db-wal"] == nil { self.watch("chat.db-wal") }
            }
            self.soon()
        }
        source.setCancelHandler { close(fd) }
        source.resume()
        sources[name] = source
    }

    /// Writes arrive in bursts; look once they settle.
    func soon() {
        if pending { return }
        pending = true
        queue.asyncAfter(deadline: .now() + 0.12) {
            self.pending = false
            self.check(heartbeat: false)
        }
    }

    func check(heartbeat: Bool) {
        let token = self.token()
        if token != last && !token.isEmpty {
            last = token
            say("change " + token)
        } else if heartbeat {
            say("alive")
        }
    }

    /// The same fingerprint the client queries: new rows, reads, deliveries,
    /// edits and unsends all move it.
    func token() -> String {
        if db == nil {
            let path = dir + "/chat.db"
            if sqlite3_open_v2(path, &db, SQLITE_OPEN_READONLY, nil) != SQLITE_OK {
                sqlite3_close(db)
                db = nil
                return ""
            }
            sqlite3_busy_timeout(db, 500)
        }
        var stmt: OpaquePointer?
        let sql = "SELECT MAX(ROWID), MAX(date_read), MAX(date_delivered), MAX(date_edited), MAX(date_retracted) FROM message"
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK else {
            sqlite3_close(db)
            db = nil
            return ""
        }
        defer { sqlite3_finalize(stmt) }
        guard sqlite3_step(stmt) == SQLITE_ROW else { return "" }
        return (0..<5).map { String(sqlite3_column_int64(stmt, Int32($0))) }.joined(separator: ",")
    }
}

func watch() -> Never {
    let watcher = Watcher()
    watcher.start()
    // The client's SSH session closing ends stdin: stop with it.
    DispatchQueue.global().async {
        while readLine() != nil {}
        exit(0)
    }
    dispatchMain()
}

// MARK: awake

final class Awake {
    var assertion: IOPMAssertionID = 0
    var held = false

    func onPower() -> Bool {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let kind = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() as String?
        else { return true }  // A desktop Mac reports no battery: always on power.
        return kind == kIOPMACPowerKey
    }

    func update() {
        let want = onPower()
        if want && !held {
            let reason = "STAR/MESSAGES keeps the Mac reachable while it is on power" as CFString
            held = IOPMAssertionCreateWithName(
                kIOPMAssertPreventUserIdleSystemSleep as CFString,
                IOPMAssertionLevel(kIOPMAssertionLevelOn), reason, &assertion) == kIOReturnSuccess
            say(held ? "awake: on power, holding" : "awake: could not hold")
        } else if !want && held {
            IOPMAssertionRelease(assertion)
            held = false
            say("awake: on battery, released")
        }
    }
}

func awake() -> Never {
    let state = Awake()
    state.update()
    let context = Unmanaged.passUnretained(state).toOpaque()
    if let source = IOPSNotificationCreateRunLoopSource({ context in
        guard let context = context else { return }
        Unmanaged<Awake>.fromOpaque(context).takeUnretainedValue().update()
    }, context)?.takeRetainedValue() {
        CFRunLoopAddSource(CFRunLoopGetCurrent(), source, .defaultMode)
    }
    CFRunLoopRun()
    exit(0)
}

switch CommandLine.arguments.dropFirst().first {
case "watch": watch()
case "awake": awake()
case "version": say("1")
default:
    FileHandle.standardError.write("usage: agent watch|awake|version\n".data(using: .utf8)!)
    exit(2)
}
