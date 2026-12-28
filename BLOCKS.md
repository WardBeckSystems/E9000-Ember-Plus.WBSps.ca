# Block diagrams: Ember-Plus.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## E9000 Node Ember+ Node (provider)

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/provider.rs](rust/src/provider.rs), [rust/src/s101.rs](rust/src/s101.rs), [rust/src/tree.rs](rust/src/tree.rs), [rust/src/tap.rs](rust/src/tap.rs), [rust/src/store.rs](rust/src/store.rs), [rust/src/bonjour.rs](rust/src/bonjour.rs)

```mermaid
flowchart LR
    E9000_Node__announce(["BONJOUR"])
    E9000_Node__tcp(["TCP 9000"])
    E9000_Node__frames["S101 DECODE"]
    E9000_Node__glow["GLOW DECODE"]
    E9000_Node__access{{"CONTROL SWITCH"}}
    E9000_Node__holds[["TALK KEY HOLDS"]]
    E9000_Node__tree[("WBS EMBER TREE")]
    E9000_Node__tap[("TAP ROUTES")]
    E9000_Node__watch>"WATCH"]
    E9000_Node__send(["GLOW / S101 SEND"])
    E9000_Node__tcp --> E9000_Node__frames
    E9000_Node__frames --> E9000_Node__glow
    E9000_Node__glow --> E9000_Node__tree
    E9000_Node__announce -.-> E9000_Node__tcp
    E9000_Node__glow --> E9000_Node__access
    E9000_Node__access --> E9000_Node__tree
    E9000_Node__access --> E9000_Node__holds
    E9000_Node__holds -.-> E9000_Node__tree
    E9000_Node__tree --> E9000_Node__tap
    E9000_Node__tap --> E9000_Node__tree
    E9000_Node__glow -.-> E9000_Node__watch
    E9000_Node__tree --> E9000_Node__watch
    E9000_Node__tree --> E9000_Node__send
    E9000_Node__watch --> E9000_Node__send
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| BONJOUR | output | Announces _ember._tcp while ADVERTISE is on and the tree is served on the network | – |
| TCP 9000 | input | Port 9000 (WBS_EMBER_PORT), at most 32 consumers, one thread each; a taken port is retried every 30 s | – |
| S101 DECODE | processor | First byte must be 0xFE; CRC-16 checked frames, message at most 16 MiB, keep-alives answered | – |
| GLOW DECODE | processor | BER Glow 2.50: GetDirectory, Subscribe, Unsubscribe, Invoke, value set, matrix connection | – |
| CONTROL SWITCH | switch | Writes need CONTROL on (default on) and a peer allowed by WBS_CONTROL_PEERS | – |
| TALK KEY HOLDS | control | Momentary keys are released when the holder goes: keep-alive each 1 s, closed after 3 s of silence | – |
| WBS EMBER TREE | store | identity, modules as their IS-12 objects, router matrix and names; text cut at 8192 bytes, module list cached 10 s | – |
| TAP ROUTES | store | Parameter registry, module GET and POST routes, /api/router and /api/mxl; an API value waits at most 5 ms | – |
| WATCH | detector | Each 1 s after 2 s quiet rereads 24 watched directories in turn (at most 512 per consumer); sends changes | – |
| GLOW / S101 SEND | output | Answers, changes and writes (broadcast to every consumer) in 1024 byte packets | – |

## E9000 Viewer Ember+ Providers and Viewer

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/viewer.rs](rust/src/viewer.rs), [rust/src/connection.rs](rust/src/connection.rs), [rust/src/s101.rs](rust/src/s101.rs), [rust/src/bonjour.rs](rust/src/bonjour.rs), [web/index.ts](web/index.ts)

```mermaid
flowchart LR
    E9000_Viewer__finder[("PROVIDER LIST")]
    E9000_Viewer__api[["API /api/ember"]]
    E9000_Viewer__check["VALUE CHECK"]
    E9000_Viewer__tcp(["TCP CONNECT"])
    E9000_Viewer__frames(["S101 / GLOW DECODE"])
    E9000_Viewer__cache[("TREE CACHE")]
    E9000_Viewer__view(["VIEW REPLY"])
    E9000_Viewer__finder -.-> E9000_Viewer__api
    E9000_Viewer__api -.-> E9000_Viewer__tcp
    E9000_Viewer__api --> E9000_Viewer__check
    E9000_Viewer__check --> E9000_Viewer__tcp
    E9000_Viewer__tcp --> E9000_Viewer__frames
    E9000_Viewer__frames --> E9000_Viewer__cache
    E9000_Viewer__cache --> E9000_Viewer__view
    E9000_Viewer__cache -.-> E9000_Viewer__check
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| PROVIDER LIST | store | This Tap, providers heard on _ember._tcp and host:port added by hand (saved in ember.json) | – |
| API /api/ember | control | GET ?open= and expand= pick the provider and nodes; POST set, connect, invoke | – |
| VALUE CHECK | processor | A value or argument must fit the declared type or enum name, else it is refused and not sent | – |
| TCP CONNECT | output | One provider open at a time, default port 9000, 3 s connect, closed 20 s after the last ask | – |
| S101 / GLOW DECODE | input | CRC checked S101 frames and Glow; keep-alive every 5 s, lost after 5 s without an answer | – |
| TREE CACHE | store | Elements merged by path, stream values applied; subscribes the streams of open nodes | – |
| VIEW REPLY | output | Opened nodes only, at most 3000 elements, the last 20 write results and the counts | – |

## E9000 Test Ember+ Test

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/tester.rs](rust/src/tester.rs), [rust/src/connection.rs](rust/src/connection.rs)

```mermaid
flowchart LR
    E9000_Test__api[["TEST REQUEST"]]
    E9000_Test__tcp(["OWN CONNECTION"])
    E9000_Test__walk["TREE WALK"]
    E9000_Test__checks>"CHECKS"]
    E9000_Test__result(["PASS / WARN / FAIL"])
    E9000_Test__api -.-> E9000_Test__tcp
    E9000_Test__tcp --> E9000_Test__walk
    E9000_Test__walk --> E9000_Test__checks
    E9000_Test__checks --> E9000_Test__result
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| TEST REQUEST | control | POST /api/ember {test: host:port} | – |
| OWN CONNECTION | output | A TCP connection of its own, 3 s connect; keep-alive answer expected in 2 s; writes no values | – |
| TREE WALK | processor | GetDirectory on every online node: at most 50 000 elements and 90 s, 5 s per answer; streams read 1 s | – |
| CHECKS | detector | connect, keep-alive, root, framing, decode, walk, numbers, parameters, matrices, functions, streams | – |
| PASS / WARN / FAIL | output | Each check's grade and detail in GET /api/ember | – |
