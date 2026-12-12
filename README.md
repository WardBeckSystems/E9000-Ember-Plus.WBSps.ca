# Ember+ · WBSps.ca

The Ward-Beck Audio Tap's **Ember+**, as a module: its face (`web/`, a tab of the XTM Discovery bay, **EMBER+**) and its Tap plugin (`rust/`, crate `wbs-ember`), together.

## Transmitter: the WBS Ember tree

An Ember+ provider (Glow DTD 2.50 over S101, TCP) on **:9000** (`WBS_EMBER_PORT`). It serves every interface while the install profile announces, and announces itself on Bonjour as `_ember._tcp`. Otherwise it serves this machine only (127.0.0.1). The tree is built from the Tap as it is when asked:

| Path | Element | What |
|---|---|---|
| `1` | node **WBS Ember tree** | the Tap |
| `1.1` | node `identity` | product, host, version, port, control |
| `1.2` | node `NMOS-IS-12` | one node per Tap module: its **NMOS IS-12 device** |
| `1.2.m.2` | node `DeviceManager` | module, uuid, serial, version, href (its IS-12 control), ncVersion |
| `1.2.m.3` | node `ClassManager` | the control classes it uses |
| `1.2.m.<oid>` | node (`WbsApiEndpoint`) | an API block: `path`, `methods`, `value` (what GET answers), function `Post(body)` |
| `1.2.m.<oid>` | parameter (`Wbs*Parameter`) | a module parameter: boolean, real (range, step, unit), enum, string; an action is the function `Fire()` |
| `1.3` | node `connections` | |
| `1.3.1` | matrix `router` | nToN: targets = the router's 44 destinations (RTR 1-12, INS CH 1-24, INS SG 1-8), sources = the MXL flows, connections = the routes |
| `1.3.2` | node `names` | the matrix's labels: `1` targets, `2` sources |
| `1.3.3` | node `IS-05` | one node per NMOS receiver (the IS-05 rack's list): id, sender, active, transport, node, device |

- The oids are the ones the module's own IS-12 control gives its objects (`wbs_is12::model`), so the same object has the same number in both.
- A directory a consumer asked for (or a subscription) is read again once a second while it stays connected. Only what changed is sent. A write goes to every consumer at once.
- **CONTROL** is off by default. While it is off, a set is answered with the value as it stands, an invocation fails, and a connection is refused. While it is on, each write goes through the module's own POST.
- Modules, paths, labels and values carrying one broadcaster's name are left out of the tree (`tree::clean`, `tree::scrub`). A test walks the whole tree and checks that.

## Receiver: an Ember+ viewer

- Providers: this Tap's tree, those heard on Bonjour (`_ember._tcp`), and those added by hand (`host:port`; the port defaults to 9000).
- One provider open at a time, kept open while the face asks for it. It walks only the nodes that are opened. It shows every element's fields and sets parameters (an enum by its name). It invokes functions and shows their results. It shows a matrix as a crosspoint grid, with its labels, and connects or disconnects each crosspoint.
- Keep-alives sent every 5 s; the provider's own answered.

## Tester

`TEST` walks the open provider's whole tree on a connection of its own and checks it. It is read only and sets nothing. Each check is a lamp: green pass, yellow warn, red fail.

| Check | Passes when |
|---|---|
| connect | the TCP connection opens (time) |
| keep-alive | a keep-alive request is answered (time) |
| root | GetDirectory on the root is answered with elements |
| framing | every S101 frame's CRC is good, no frame broken (multi-packet messages counted) |
| decode | every message decodes as Glow |
| walk | every node's and matrix's GetDirectory is answered (elements, nodes, slowest answer) |
| numbers | every element has an identifier, unique among its siblings |
| parameters | each value is of its declared type, an enum's value is one of its entries, min ≤ value ≤ max |
| matrices | targets and sources as counted; every connection between a target and sources it lists; the labels' base paths are in the tree |
| functions | arguments and results described |

## API (on the Tap, `localhost:8467`)

    GET  /api/ember[?open=<host:port>&expand=<path>,<path>…]
                     {transmit, receive: {providers, manual, open}, test, events}
    POST /api/ember  {"control": bool} | {"advertise": bool} | {"add": "host:port"} | {"remove": "host:port"}
                     | {"test": "host:port"}
                     | {"set": {addr, path: "1.2.3", value}}
                     | {"connect": {addr, path, target, sources: [..], operation: "absolute"|"connect"|"disconnect"}}
                     | {"invoke": {addr, path, arguments: [..]}}

Saved in `ember.json` beside the Tap's log. `WBS_EMBER_LIVE=1` serves every interface and announces, whatever the profile.

## Where it is mounted

- Tap: `modules/Ember-Plus.WBSps.ca` (`rust/` is a workspace member; the host plugs `wbs_ember::plug()`).
- XTM: `Ember-Plus.WBSps.ca/`. `EmberView` mounts in `src/views/discovery-view.ts` (rack page "EMBER+"), and `web/ember.css` is imported in `css/xtm.css`.

## Test

See [TEST.md](TEST.md).

The BER, S101 and Glow code is written here, in Rust. A root GetDirectory reply recorded off another provider ([LikeDotAudio/APK.plugin.protocol.EMBER](https://github.com/LikeDotAudio/APK.plugin.protocol.EMBER), MIT) is a test vector in `rust/tests/fixtures/`.

© 2016 Tony Kuzub. Ward-Beck Systems is a trademark. See LICENSE.
