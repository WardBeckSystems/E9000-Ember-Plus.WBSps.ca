# E9000 Ember+: the WBS Ember tree, an Ember+ viewer and a tester

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### E9000 Node Ember+ Node (provider)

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

### E9000 Viewer Ember+ Providers and Viewer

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

### E9000 Test Ember+ Test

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

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **E9000 Ember+ Node** | SERVES THE WBS EMBER TREE | [#discovery-7](https://xtm.wbsps.ca/#discovery-7) | new module | [wbs-ember](https://github.com/WardBeckSystems/E9000-Ember-Plus.WBSps.ca/tree/main/rust/src) |
| **E9000 Ember+ Providers** | THE EMBER+ PROVIDERS TO OPEN | [#discovery-7](https://xtm.wbsps.ca/#discovery-7) | new module | [wbs-ember](https://github.com/WardBeckSystems/E9000-Ember-Plus.WBSps.ca/tree/main/rust/src) |
| **E9000 Ember+ Viewer** | THE TREE OF ONE PROVIDER, LIVE | [#discovery-7](https://xtm.wbsps.ca/#discovery-7) | new module | [wbs-ember](https://github.com/WardBeckSystems/E9000-Ember-Plus.WBSps.ca/tree/main/rust/src) |
| **E9000 Ember+ Test** | CHECKS THE WHOLE TREE OF A PROVIDER | [#discovery-7](https://xtm.wbsps.ca/#discovery-7) | new module | [wbs-ember](https://github.com/WardBeckSystems/E9000-Ember-Plus.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

Ember-Plus.WBSps.ca holds the **Ember+** module of the Ward-Beck Audio Tap: its face (`web/`) and its Tap plugin
(`rust/`, crate `wbs-ember`).

- The XTM shows it as the **EMBER+** tab of the Discovery bay. Each module has the model number **E9000**: the port of
  the tree. The text at the foot tells them apart.
- The Ward-Beck Audio Tap runs it (`/api/ember`, crate `wbs-ember`).
- The user asked for it (user, 2026-12-12: "an ember+ viewer and tester … I would like to transmit an ember tree that
  is all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree").

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

- E9000 Ember+ Node
- E9000 Ember+ Providers
- E9000 Ember+ Viewer
- E9000 Ember+ Test

### E9000 Ember+ Node

#### What it is for

This module offers the whole Audio Tap to Ember+ controllers as one tree. Ember+ is a control protocol that many broadcast mixers, routers and control panels use. It also adds other providers for the viewer beside it.

#### How it works

The Audio Tap is an Ember+ provider on TCP (Transmission Control Protocol) port 9000. A consumer connects to the address of this computer and port 9000. The tree has the parameters of each Tap module and a matrix with the routes of the router. Changes go to the consumers without a new question.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **CONTROL** | Permits consumers to set values, connect crosspoints and call functions. When it is off, they can only read. It starts on, and lights in a warning colour. |
| 2 | **ADVERTISE** | Announces the tree on Bonjour, so that consumers find it. It starts on. |
| 3 | **TEST** | Checks the provider that is open in the viewer. With no open provider, it checks the tree of this Tap. The result shows in EMBER+ TEST. |
| 4 | **State screen** | Shows ON BONJOUR, SERVED or LOCAL, the port, and the number of consumers. LOCAL means that only this computer can connect. |
| 5 | **Address box** | Takes the address of a provider as host:port. Without a port, the Tap uses 9000. |
| 6 | **ADD** | Adds the provider and opens it in the viewer. |

#### How to connect an Ember+ controller to the Tap

1. Push ADVERTISE until it lights.
2. Push CONTROL until it lights, if the controller must change values.
3. Set the address of this computer and port 9000 in the controller.
4. Open the tree in the controller.
5. Look at the state screen.

**Result:** The state screen shows one more CONSUMER, and the controller shows the WBS Ember tree.

#### How to route a signal from a controller

1. Connect the controller to port 9000.
2. Open connections, then router, in its tree.
3. Connect a source to a target in that matrix.

**Result:** The router of the Tap makes the same route.

#### How to look at the tree of another device

1. Type the address and port of the device in the address box.
2. Push ADD.

**Result:** The device is in EMBER+ PROVIDERS, and its tree opens in the viewer.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The state screen shows NO TAP. | The Audio Tap does not run on this computer. | Start the Ward-Beck Audio Tap on this computer. If you do not have it, push the NO TAP screen to download it. |
| The screen shows PORT TAKEN. | Another Ember+ program on this computer uses port 9000. | Stop that program, or start the Tap with another port in WBS\_EMBER\_PORT. |
| The screen shows LOCAL, and other computers cannot connect. | The install profile of the Tap does not serve the network. | Install the Tap again with a profile that announces. |
| The controller shows values but its changes come back. | CONTROL is off. | Push CONTROL until it lights. |

#### Good to know

- At most 32 consumers can be connected at the same time.
- A talk key that a consumer holds is released when its connection stops.

### E9000 Ember+ Providers

#### What it is for

This module lists the Ember+ trees that you can open: this Tap, the devices that announce themselves and the addresses that you added. Start here to look at a tree.

#### How it works

The Audio Tap listens to Bonjour for providers. One provider can be open at a time. Its tree shows in EMBER+ VIEWER, and TEST in EMBER+ NODE checks it.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **List** | Shows the name and the address of each provider. Push a line to open it, and push it again to close it. The line lights while the provider is open and answers. |
| 2 | **×** | On a line that you added. Forgets a provider that you added by hand. |

#### How to open a provider

1. Find the device by its name or address.
2. Push its line.
3. Wait until the line lights.
4. Look at EMBER+ VIEWER.

**Result:** The tree of the device shows in the viewer.

#### How to remove a provider that you do not need

1. Find the line that has ×.
2. Push ×.

**Result:** The line goes away. If it was open, the viewer closes it.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The list shows “Listening…”. | No provider is known. | Type the address of the device in EMBER+ NODE and push ADD. |
| The line does not light. | The device does not answer at that address. | Read the cause in the viewer. Then test the address, the port and the firewall. |
| A device is on the network but not in the list. | It does not announce itself on Bonjour. | Add it by its address in EMBER+ NODE. |

### E9000 Ember+ Viewer

#### What it is for

This wide module shows the tree of one Ember+ provider with live values. Use it to find the path of a parameter, to try a value or to make a crosspoint.

#### How it works

The viewer reads only the nodes that you open. It then follows each change, and also the meters in that node. Your changes go to the provider, and the tree shows what the provider answers. The marks in the tree tell the kind: ▸ is a node, = a parameter, # a matrix and ƒ a function.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Tree** | Shows the elements and the values of the parameters. Push a node to open or close it. Push another element to see its fields. |
| 2 | **Fields** | Show the path, kind, type, access, range and other facts of the picked element. |
| 3 | **value** | In the fields of a parameter. Shows the value of the parameter. Push it to change it. Type the value and push Enter, or pick from the list. Escape stops the change. |
| 4 | **Crosspoints** | In the fields of a matrix. Show the matrix as a grid of targets and sources. Push a crosspoint to connect or disconnect it. |
| 5 | **CONNECT** | In the fields of a large matrix. Connects the target and the source that you pick in the two lists. A large matrix has this key in place of the grid. |
| 6 | **INVOKE** | In the fields of a function. Calls the function with the values that you typed. The answer shows as result. |
| 7 | **Message line** | Below the fields. Shows sent, invoked, or the error. |

#### How to change a parameter

1. Push a provider in EMBER+ PROVIDERS.
2. Push the nodes until you see the parameter.
3. Push the parameter and read its range.
4. Push value, type the new value and push Enter.

**Result:** The message line shows sent, and the tree shows the new value.

#### How to find the path of a parameter for a control panel

1. Open the nodes until you see the parameter.
2. Push the parameter.
3. Read path in the fields.

**Result:** You have the number path, such as 1.2.3, to type in the panel.

#### How to make a crosspoint

1. Push the matrix in the tree.
2. Find the target at the left and the source at the top.
3. Push the box where they meet.

**Result:** The box lights when the provider made the connection.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The value does not change after Enter. | The provider refused it: the value is out of range or control is off. | Read refused and range in the fields. For this Tap, push CONTROL in EMBER+ NODE. |
| A push on value does nothing. | The access of the parameter is read. | Look for a parameter with the access read/write. |
| The tree shows “Walking…” and nothing else. | The provider is slow or gives no elements. | Wait. Then push TEST in EMBER+ NODE to find the cause. |

### E9000 Ember+ Test

#### What it is for

This module checks an Ember+ provider from top to bottom and gives a verdict. Use it when a controller and a device do not understand each other.

#### How it works

The test opens its own connection to the provider, reads the whole tree and compares it with the rules of Ember+. It changes nothing on the device. Each check has a lamp: green is pass, yellow is a warning and red is a fault.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Verdict** | Shows EMBER+ TESTING… during a test, then EMBER+ TEST with PASS, WARN or FAIL. It is the title at the foot. |
| 2 | **Head line** | Shown after a test. Shows the address, the number of elements and the time of the test in ms. |
| 3 | **Checks** | Show a lamp, a name and the detail of each check: connect, keep-alive, root, framing, decode, walk, numbers, parameters, matrices and functions. |

#### How to test a device

1. Push the device in EMBER+ PROVIDERS.
2. Wait until its line lights.
3. Push TEST in EMBER+ NODE.
4. Wait until the title shows a verdict.
5. Read the detail of each yellow or red lamp.

**Result:** You have a list of faults to give to the maker of the device.

#### How to test the tree of this Tap

1. Push the open line in EMBER+ PROVIDERS to close it.
2. Push TEST in EMBER+ NODE.
3. Read the verdict at the foot.

**Result:** The title shows PASS when the tree is correct.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The lamp of connect is red. | The device does not answer at that address. | Test the address, the port and the firewall. Then push TEST again. |
| The test takes a long time. | The device has a large tree, or it answers slowly. | Wait for the verdict. Then read the slowest answer at walk. |
| The test checked the wrong device. | TEST uses the open provider, or this Tap when none is open. | Open the correct provider first, and push TEST again. |
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the E9000 Ember+ Node" height="420">
<img src="docs/front-e9000-ember-providers.png" alt="The front of the E9000 Ember+ Providers" height="420">
<img src="docs/front-e9000-ember-viewer.png" alt="The front of the E9000 Ember+ Viewer" height="420">
<img src="docs/front-e9000-ember-test.png" alt="The front of the E9000 Ember+ Test" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: DISCOVERY in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number E9000 for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#discovery-7](https://xtm.wbsps.ca/#discovery-7). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**E9000 Ember+ Node**

1. PUSH ADVERTISE until it lights: controllers see it.
2. WATCH CONTROL lit: others may set values.
3. TYPE a provider address in the box.
4. PUSH ADD to open it.
5. WATCH the port. The count shows who reads.

**E9000 Ember+ Providers**

1. PICK a provider in the list.
2. PUSH × to forget one you added.
3. WATCH its key light. The tree opens beside.

**E9000 Ember+ Viewer**

1. PICK a provider in the list beside it.
2. PICK a node to open it.
3. PICK a parameter to see its fields.
4. PUSH its value to edit it.
5. TYPE the new value, then Enter.
6. WATCH the new value in the tree.

**E9000 Ember+ Test**

1. PICK a provider in the list.
2. PUSH TEST on the first module.
3. WATCH the lamps. Green is pass, red fail.
<!-- /made:use -->

The tab has four modules. EMBER+ NODE serves this Tap's tree to other equipment. EMBER+ PROVIDERS lists the trees that
you can open. EMBER+ VIEWER shows the open tree. EMBER+ TEST checks it. To look at a tree, start at EMBER+ PROVIDERS:
click a provider, then open its nodes in the viewer. CONTROL is on by default: other equipment can also write. Push CONTROL to make the tree read only.
The Tap keeps your choice.

## Controls

| Control | What it does |
|---|---|
| CONTROL (EMBER+ NODE) | Consumers can set, connect and invoke (off: read only). Lit in a warning colour while on. |
| ADVERTISE | Announces the WBS Ember tree on Bonjour (`_ember._tcp`) |
| TEST | Tests the open provider (or this Tap's tree) |
| The screen | `LOCAL`, `ON BONJOUR` or `SERVED`, the port and the number of consumers, or `PORT TAKEN`, `NO TAP` |
| The form | `host:port` and **Add**: adds a provider and opens it |
| EMBER+ PROVIDERS | One row for each provider. Click to open it in the viewer (lit while open). × forgets a provider added by hand. |
| EMBER+ VIEWER | The tree: click a node to open or close it, click an element to see its fields. Click the value of a read/write parameter to set it (Enter sends, Escape stops). INVOKE runs a function. A matrix shows its crosspoints (or a list and a CONNECT bar when it is too big). |
| EMBER+ TEST | The verdict, then one lamp for each check, with its detail |

The viewer subscribes to the streams (meters) of each open node, and unsubscribes when the node or the viewer closes.

## Ins and outs

<!-- made:io -->
In: data only, no audio; out: data only, no audio.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/ember`**

```json
{
  "transmit": {
    "tree": "WBS Ember tree",
    "port": 9000,
    "local_only": true,
    "control": false,
    "advertise": true,
    "announced": false,
    "consumers": []
  },
  "receive": { "providers": [{ "…": "3 keys" }], "manual": [], "open": null },
  "test": null,
  "events": [],
  "announce": false
}
```

**`POST /api/ember`**. The answer is the new state, as `GET` gives it.

```jsonc
{"control":true}
{"add":"192.0.2.10:9000"}
{"remove":"192.0.2.10:9000"}
```
<!-- /made:api -->

On the Tap, `localhost:8467`:

```
GET  /api/ember[?open=<host:port>&expand=<path>,<path>…]
                 {transmit, receive: {providers, manual, open}, test, events}
POST /api/ember  {"control": bool} | {"advertise": bool} | {"add": "host:port"} | {"remove": "host:port"}
                 | {"test": "host:port"}
                 | {"set": {addr, path: "1.2.3", value}}
                 | {"connect": {addr, path, target, sources: [..], operation: "absolute"|"connect"|"disconnect"}}
                 | {"invoke": {addr, path, arguments: [..]}}
```

| Field | Contents |
|---|---|
| `transmit` | `tree`, `port`, `serving`, `port_taken`, `local_only`, `control`, `advertise`, `announced`, `consumers[]` (`peer`, `since`, `watched`, `requests`) |
| `receive` | `providers[]` (`addr`, `name`, `mine` / `heard` / `manual`), `manual`, `open` (`addr`, `state`, `error`, `elements`, `known`, `results`, `stats`) |
| `test` | `addr`, `running`, `started`, `took_ms`, `verdict`, `elements`, `checks[]` (`name`, `grade`, `detail`) |
| `events[]` | `t`, `msg` (max. 100) |
| `announce` | The install profile announces |

The reply to a `POST` is the `GET` reply. The Tap keeps the settings in `ember.json` beside its log (`WBS_EMBER_FILE`
moves it). `WBS_EMBER_LIVE=1` serves each interface and announces, whatever the profile.

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-ember`](https://github.com/WardBeckSystems/E9000-Ember-Plus.WBSps.ca/tree/main/rust/src)

<details>
<summary>224 public items</summary>

| Public item | What it does |
|---|---|
| `const UNIVERSAL: u8 = 0` (`ber`) | The tag class universal. |
| `const APPLICATION: u8 = 1` (`ber`) | The tag class application. |
| `const CONTEXT: u8 = 2` (`ber`) | The tag class context. |
| `const BOOLEAN: u32 = 1` (`ber`) | The UNIVERSAL tag number of boolean. |
| `const INTEGER: u32 = 2` (`ber`) | The UNIVERSAL tag number of integer. |
| `const OCTET_STRING: u32 = 4` (`ber`) | The UNIVERSAL tag number of octet string. |
| `const NULL: u32 = 5` (`ber`) | The UNIVERSAL tag number of null. |
| `const REAL: u32 = 9` (`ber`) | The UNIVERSAL tag number of real. |
| `const UTF8: u32 = 12` (`ber`) | The UNIVERSAL tag number of UTF8String. |
| `const RELATIVE_OID: u32 = 13` (`ber`) | The UNIVERSAL tag number of RELATIVE-OID (relative object identifier). |
| `const SEQUENCE: u32 = 16` (`ber`) | The UNIVERSAL tag number of sequence. |
| `const SET: u32 = 17` (`ber`) | The UNIVERSAL tag number of set. |
| `struct Tlv` (`ber`) | One TLV (Type-Length-Value): its tag (class, number), and bytes or children. |
| `enum TlvValue` (`ber`) | The value of a TLV: primitive bytes or constructed children. |
| `fn primitive(class: u8, tag: u32, bytes: Vec<u8>) -> Tlv` (`ber`, `Tlv`) | Gives a primitive TLV. |
| `fn constructed(class: u8, tag: u32, kids: Vec<Tlv>) -> Tlv` (`ber`, `Tlv`) | Gives a constructed TLV. |
| `fn context_field(field_number: u32, inner: Tlv) -> Tlv` (`ber`, `Tlv`) | Gives [field_number] EXPLICIT around one value. |
| `fn application(application_number: u32, kids: Vec<Tlv>) -> Tlv` (`ber`, `Tlv`) | Gives an APPLICATION container. |
| `fn sequence(kids: Vec<Tlv>) -> Tlv` (`ber`, `Tlv`) | Gives a SEQUENCE. |
| `fn set(kids: Vec<Tlv>) -> Tlv` (`ber`, `Tlv`) | Gives a SET. |
| `fn integer(value: i64) -> Tlv` (`ber`, `Tlv`) | Gives an INTEGER. |
| `fn real(value: f64) -> Tlv` (`ber`, `Tlv`) | Gives a REAL. |
| `fn boolean(value: bool) -> Tlv` (`ber`, `Tlv`) | Gives a BOOLEAN. |
| `fn utf8(text: &str) -> Tlv` (`ber`, `Tlv`) | Gives a UTF8String. |
| `fn octets(octets: &[u8]) -> Tlv` (`ber`, `Tlv`) | Gives an OCTET STRING. |
| `fn null() -> Tlv` (`ber`, `Tlv`) | Gives a NULL. |
| `fn relative_oid(path: &[u32]) -> Tlv` (`ber`, `Tlv`) | Gives a RELATIVE-OID of a path. |
| `fn kids(&self) -> &[Tlv]` (`ber`, `Tlv`) | Gives the children (empty for a primitive). |
| `fn bytes(&self) -> &[u8]` (`ber`, `Tlv`) | Gives the bytes (empty for a constructed TLV). |
| `fn field(&self, field_number: u32) -> Option<&Tlv>` (`ber`, `Tlv`) | Gives the value in the child [field_number] (context class) of a constructed TLV. |
| `fn as_integer(&self) -> Option<i64>` (`ber`, `Tlv`) | Gives the value of an INTEGER (None for other types). |
| `fn as_text(&self) -> Option<String>` (`ber`, `Tlv`) | Gives the text of a UTF8String (None for other types). |
| `fn as_boolean(&self) -> Option<bool>` (`ber`, `Tlv`) | Gives the value of a BOOLEAN (None for other types). |
| `fn as_relative_oid(&self) -> Option<Vec<u32>>` (`ber`, `Tlv`) | Gives the path of a RELATIVE-OID (None for other types or a cut value). |
| `fn encode(&self) -> Vec<u8>` (`ber`, `Tlv`) | Gives the bytes on the wire (definite lengths). |
| `fn integer_bytes(value: i64) -> Vec<u8>` (`ber`) | Gives the INTEGER content: two's complement, in the fewest bytes. |
| `fn integer_of(bytes: &[u8]) -> Option<i64>` (`ber`) | Reads INTEGER content (1 … 8 bytes). |
| `fn real_bytes(value: f64) -> Vec<u8>` (`ber`) | Gives the REAL content as Lawo's libember writes it: base 2, the exponent of the leading bit and the mantissa in the fewest bytes. |
| `fn real_of(bytes: &[u8]) -> Option<f64>` (`ber`) | Reads REAL content: binary (as libember reads it, see `real_bytes`), the special values, or decimal. |
| `fn relative_oid_bytes(path: &[u32]) -> Vec<u8>` (`ber`) | Gives the RELATIVE-OID content of a path. |
| `fn relative_oid_of(bytes: &[u8]) -> Option<Vec<u32>>` (`ber`) | Reads RELATIVE-OID content (None when an arc is too large or cut). |
| `enum BerError` (`ber`) | The reason why a read failed. |
| `fn read(bytes: &[u8]) -> Result<(Tlv, &[u8]), BerError>` (`ber`) | Reads one TLV from the start of `bytes`. |
| `const WRITE_TIMEOUT: Duration = Duration::from_secs(5)` (`connection`) | The longest time that one write can make no progress. |
| `struct ConsumerConnection` (`connection`) | A consumer connection and what it learned. |
| `fn address_of(typed: &str) -> String` (`connection`) | Gives "host:port" (the port 9000 when there is no port). |
| `fn open(typed_address: &str, timeout: Duration) -> Result<ConsumerConnection, String>` (`connection`, `ConsumerConnection`) | Opens a TCP (Transmission Control Protocol) connection to `typed_address` in at most `timeout`. |
| `fn keepalive(&mut self) -> Result<(), String>` (`connection`, `ConsumerConnection`) | Sends a keep-alive request and notes the time. |
| `fn keepalive_overdue(&self, limit: Duration) -> bool` (`connection`, `ConsumerConnection`) | True when a keep-alive request is out and nothing at all came from the provider for `limit` since. |
| `fn get_directory(&mut self, path: &[u32]) -> Result<(), String>` (`connection`, `ConsumerConnection`) | Sends GetDirectory on `path` (the root when empty). |
| `fn subscribe(&mut self, path: &[u32], on: bool) -> Result<(), String>` (`connection`, `ConsumerConnection`) | Sends Subscribe or Unsubscribe on `path`. |
| `fn set(&mut self, path: &[u32], value: Value) -> Result<(), String>` (`connection`, `ConsumerConnection`) | Sends a new value for the parameter at `path`. |
| `fn connect(&mut self, path: &[u32], target: u32, sources: &[u32], operation: i64) -> Result<(), String>` (`connection`, `ConsumerConnection`) | Sends a connection change of the matrix at `path`. |
| `fn invoke(&mut self, path: &[u32], arguments: &[Value]) -> Result<i32, String>` (`connection`, `ConsumerConnection`) | Invokes the function at `path`. |
| `fn pump(&mut self, wait: Duration) -> Result<Vec<Element>, String>` (`connection`, `ConsumerConnection`) | Reads for at most `wait`. |
| `fn unwalked(&self) -> Vec<Vec<u32>>` (`connection`, `ConsumerConnection`) | Gives the nodes (and matrices) known whose directory was not asked, apart from the offline ones. |
| `fn offline(&self, path: &[u32]) -> bool` (`connection`, `ConsumerConnection`) | True when the element at `path`, or a node above it, is offline. |
| `const ROOT: u32 = 0` (`glow`) | The APPLICATION tag of a root. |
| `const PARAMETER: u32 = 1` (`glow`) | The APPLICATION tag of a parameter. |
| `const COMMAND: u32 = 2` (`glow`) | The APPLICATION tag of a command. |
| `const NODE: u32 = 3` (`glow`) | The APPLICATION tag of a node. |
| `const ELEMENT_COLLECTION: u32 = 4` (`glow`) | The APPLICATION tag of an element collection. |
| `const STREAM_ENTRY: u32 = 5` (`glow`) | The APPLICATION tag of a stream entry. |
| `const STREAM_COLLECTION: u32 = 6` (`glow`) | The APPLICATION tag of a stream collection. |
| `const STRING_INTEGER_PAIR: u32 = 7` (`glow`) | The APPLICATION tag of a string integer pair. |
| `const STRING_INTEGER_COLLECTION: u32 = 8` (`glow`) | The APPLICATION tag of a string integer collection. |
| `const STREAM_DESCRIPTION: u32 = 12` (`glow`) | The APPLICATION tag of a stream description. |
| `const QUALIFIED_PARAMETER: u32 = 9` (`glow`) | The APPLICATION tag of a qualified parameter. |
| `const QUALIFIED_NODE: u32 = 10` (`glow`) | The APPLICATION tag of a qualified node. |
| `const ROOT_ELEMENT_COLLECTION: u32 = 11` (`glow`) | The APPLICATION tag of a root element collection. |
| `const MATRIX: u32 = 13` (`glow`) | The APPLICATION tag of a matrix. |
| `const TARGET: u32 = 14` (`glow`) | The APPLICATION tag of a target. |
| `const SOURCE: u32 = 15` (`glow`) | The APPLICATION tag of a source. |
| `const CONNECTION: u32 = 16` (`glow`) | The APPLICATION tag of a connection. |
| `const QUALIFIED_MATRIX: u32 = 17` (`glow`) | The APPLICATION tag of a qualified matrix. |
| `const LABEL: u32 = 18` (`glow`) | The APPLICATION tag of a label. |
| `const FUNCTION: u32 = 19` (`glow`) | The APPLICATION tag of a function. |
| `const QUALIFIED_FUNCTION: u32 = 20` (`glow`) | The APPLICATION tag of a qualified function. |
| `const TUPLE_ITEM: u32 = 21` (`glow`) | The APPLICATION tag of a tuple item. |
| `const INVOCATION: u32 = 22` (`glow`) | The APPLICATION tag of an invocation. |
| `const INVOCATION_RESULT: u32 = 23` (`glow`) | The APPLICATION tag of an invocation result. |
| `const TEMPLATE: u32 = 24` (`glow`) | The APPLICATION tag of a template. |
| `const QUALIFIED_TEMPLATE: u32 = 25` (`glow`) | The APPLICATION tag of a qualified template. |
| `const SUBSCRIBE: i64 = 30` (`glow`) | The command subscribe. |
| `const UNSUBSCRIBE: i64 = 31` (`glow`) | The command unsubscribe. |
| `const GET_DIRECTORY: i64 = 32` (`glow`) | The command get directory. |
| `const INVOKE: i64 = 33` (`glow`) | The command invoke. |
| `const TYPE_INTEGER: i64 = 1` (`glow`) | The parameter type integer. |
| `const TYPE_REAL: i64 = 2` (`glow`) | The parameter type real. |
| `const TYPE_STRING: i64 = 3` (`glow`) | The parameter type string. |
| `const TYPE_BOOLEAN: i64 = 4` (`glow`) | The parameter type boolean. |
| `const TYPE_TRIGGER: i64 = 5` (`glow`) | The parameter type trigger. |
| `const TYPE_ENUM: i64 = 6` (`glow`) | The parameter type enum. |
| `const TYPE_OCTETS: i64 = 7` (`glow`) | The parameter type octets. |
| `fn type_name(parameter_type: i64) -> &'static str` (`glow`) | Gives the name of a parameter type. |
| `const ACCESS_READ: i64 = 1` (`glow`) | The access read. |
| `const ACCESS_WRITE: i64 = 2` (`glow`) | The access write. |
| `const ACCESS_READ_WRITE: i64 = 3` (`glow`) | The access read write. |
| `const ONE_TO_MANY: i64 = 0` (`glow`) | The matrix type one to many (Glow oneToN). |
| `const ONE_TO_ONE: i64 = 1` (`glow`) | The matrix type one to one. |
| `const MANY_TO_MANY: i64 = 2` (`glow`) | The matrix type many to many (Glow nToN). |
| `const OPERATION_ABSOLUTE: i64 = 0` (`glow`) | The connection operation absolute. |
| `const OPERATION_CONNECT: i64 = 1` (`glow`) | The connection operation connect. |
| `const OPERATION_DISCONNECT: i64 = 2` (`glow`) | The connection operation disconnect. |
| `enum Value` (`glow`) | The value of a parameter (or an argument). |
| `fn tlv(&self) -> Tlv` (`glow`, `Value`) | Gives the value as a BER TLV (Type-Length-Value). |
| `fn of(value_tlv: &Tlv) -> Option<Value>` (`glow`, `Value`) | Reads a value from a UNIVERSAL TLV (None for other types). |
| `fn json(&self) -> JsonValue` (`glow`, `Value`) | Gives the value as JSON (octets as hexadecimal, a non-finite real as text). |
| `fn from_json(json_value: &JsonValue, parameter_type: Option<i64>) -> Option<Value>` (`glow`, `Value`) | Gives a JSON value in the parameter's type (None when it does not fit). |
| `fn type_of(&self) -> i64` (`glow`, `Value`) | Gives the Glow type of the value (0 for Null). |
| `enum Kind` (`glow`) | The kind of an element. |
| `fn name(self) -> &'static str` (`glow`, `Kind`) | Gives the name of the kind ("node" …). |
| `struct Connection` (`glow`) | One matrix connection: a target, its sources, the operation and the disposition. |
| `enum ParametersLocation` (`glow`) | Where a matrix keeps the parameters of its targets, sources and connections (Glow ParametersLocation). |
| `struct NodeContents` (`glow`) | What a node carries beside the fields of every element. |
| `struct ParameterContents` (`glow`) | What a parameter carries beside the fields of every element. |
| `struct MatrixContents` (`glow`) | What a matrix carries beside the fields of every element. |
| `struct FunctionContents` (`glow`) | What a function carries beside the fields of every element. |
| `struct TemplateContents` (`glow`) | What a template definition carries beside the fields of every element. |
| `enum Contents` (`glow`) | The fields of one kind of element. |
| `fn empty(kind: Kind) -> Contents` (`glow`, `Contents`) | Gives the contents of `kind` with no field set. |
| `fn update(&mut self, new: &Contents)` (`glow`, `Contents`) | Takes each field that `new` carries in place of the old one. |
| `struct Element` (`glow`) | One element: the fields that every kind shares, and the contents of its own kind. |
| `fn new(kind: Kind, path: Vec<u32>, identifier: &str) -> Element` (`glow`, `Element`) | Gives an element with an identifier and no other fields. |
| `fn with_contents(path: Vec<u32>, identifier: &str, contents: Contents) -> Element` (`glow`, `Element`) | Gives an element with an identifier and the contents of its kind. |
| `fn bare(kind: Kind, path: Vec<u32>) -> Element` (`glow`, `Element`) | Gives an element with no identifier. |
| `fn kind(&self) -> Kind` (`glow`, `Element`) | Gives the kind that the contents are of. |
| `fn node(&self) -> Option<&NodeContents>` (`glow`, `Element`) | Gives the node's fields (None: not a node). |
| `fn parameter(&self) -> Option<&ParameterContents>` (`glow`, `Element`) | Gives the parameter's fields (None: not a parameter). |
| `fn parameter_to_change(&mut self) -> Option<&mut ParameterContents>` (`glow`, `Element`) | Gives the parameter's fields to change (None: not a parameter). |
| `fn matrix(&self) -> Option<&MatrixContents>` (`glow`, `Element`) | Gives the matrix's fields (None: not a matrix). |
| `fn matrix_to_change(&mut self) -> Option<&mut MatrixContents>` (`glow`, `Element`) | Gives the matrix's fields to change (None: not a matrix). |
| `fn function(&self) -> Option<&FunctionContents>` (`glow`, `Element`) | Gives the function's fields (None: not a function). |
| `fn template(&self) -> &[Element]` (`glow`, `Element`) | Gives the elements that a template defines (none: not a template). |
| `fn is_online(&self) -> Option<bool>` (`glow`, `Element`) | Says whether a node or a parameter is online (None: not said, or another kind). |
| `fn schema_identifiers(&self) -> Option<&String>` (`glow`, `Element`) | Gives the schemas of a node, a parameter or a matrix. |
| `fn number(&self) -> u32` (`glow`, `Element`) | Gives the last number of the path (0 for the root). |
| `fn described(mut self, description: impl Into<String>) -> Element` (`glow`, `Element`) | Gives the element with a description. |
| `fn tlv(&self, qualified: bool) -> Tlv` (`glow`, `Element`) | Gives the element as Glow: qualified (its whole path) or nested (its number). |
| `fn json(&self) -> JsonValue` (`glow`, `Element`) | Gives the element as JSON (the fields that it has). |
| `fn root(items: Vec<Tlv>) -> Vec<u8>` (`glow`) | Gives a Glow message: Root ▸ RootElementCollection of `items`. |
| `fn elements(element_list: &[Element]) -> Vec<u8>` (`glow`) | Gives a Glow message of qualified elements. |
| `fn command_tlv(command_number: i64, invocation: Option<(i32, &[Value])>) -> Tlv` (`glow`) | Gives a Command (GetDirectory with all the fields, or an Invoke with its invocation). |
| `fn command(path: &[u32], kind: Kind, command_number: i64, invocation: Option<(i32, &[Value])>) -> Vec<u8>` (`glow`) | Gives a command on the element at `path` (the root when empty), of `kind`. |
| `fn connect(path: &[u32], target: u32, sources: &[u32], operation: i64) -> Vec<u8>` (`glow`) | Gives a matrix connection change: `target` gets `sources` by `operation`. |
| `fn invocation_result(id: i32, success: bool, result: &[Value]) -> Vec<u8>` (`glow`) | Gives an InvocationResult. |
| `fn streams(entries: &[(i64, Value)]) -> Vec<u8>` (`glow`) | Gives a Glow message with a StreamCollection of (stream identifier, value). |
| `fn stream_size(format: i64) -> Option<usize>` (`glow`) | Gives the number of bytes of a value in a StreamFormat (None: not a format of the DTD). |
| `fn stream_value(format: i64, offset: i64, octets: &[u8]) -> Option<Value>` (`glow`) | Reads the value of a StreamFormat at `offset` of an octet stream entry (None: unknown format, or past the end). |
| `enum Item` (`glow`) | One item that a Glow message held. |
| `struct Decoded` (`glow`) | What a Glow message held: the items that could be read, and a warning for each part that was skipped. |
| `fn decode(bytes: &[u8]) -> Result<Decoded, String>` (`glow`) | Reads a Glow message into items, each element with its whole path. |
| `fn plug()` (`plugin`) | Registers the plugin with the host. |
| `struct Client` (`provider`) | One connected consumer. |
| `fn broadcast(changed_elements: &[Element])` (`provider`) | Sends `changed_elements` to each consumer. |
| `fn serve(listener: TcpListener, source: &'static dyn Source)` (`provider`) | Serves the tree of `source` on `listener`, with a thread for each consumer (at most 32). |
| `fn dotted(path: &[u32]) -> String` (`provider`) | Gives a path as "1.2.3". |
| `fn bind(port: u16, local: bool) -> std::io::Result<TcpListener>` (`provider`) | Binds the port: on each interface, or on this machine only (`local`). |
| `fn status() -> JsonValue` (`provider`) | Gives each consumer for GET /api/ember: peer, since, watched paths, requests. |
| `fn count() -> usize` (`provider`) | Gives the number of consumers. |
| `const BEGIN_OF_FRAME: u8 = 0xFE` (`s101`) | The begin-of-frame byte. |
| `const END_OF_FRAME: u8 = 0xFF` (`s101`) | The end-of-frame byte. |
| `const ESCAPE_BYTE: u8 = 0xFD` (`s101`) | The escape byte. |
| `const MESSAGE_EMBER: u8 = 0x0E` (`s101`) | The message type EmBER. |
| `const COMMAND_EMBER: u8 = 0x00` (`s101`) | The command: an EmBER packet. |
| `const COMMAND_KEEPALIVE_REQUEST: u8 = 0x01` (`s101`) | The command: a keep-alive request. |
| `const COMMAND_KEEPALIVE_RESPONSE: u8 = 0x02` (`s101`) | The command: a keep-alive response. |
| `const FLAG_FIRST: u8 = 0x80` (`s101`) | The flag of the first packet of a message. |
| `const FLAG_LAST: u8 = 0x40` (`s101`) | The flag of the last packet of a message. |
| `const FLAG_EMPTY: u8 = 0x20` (`s101`) | The flag of an empty packet. |
| `const DTD_GLOW: u8 = 0x01` (`s101`) | The DTD number of Glow. |
| `const GLOW_VERSION: [u8; 2] = [0x32, 0x02]` (`s101`) | Glow DTD 2.50 (minor, major), as the application bytes give it. |
| `const MAXIMUM_MESSAGE: usize = 16 << 20` (`s101`) | The largest number of payload bytes of one message (its packets joined). |
| `const PACKET: usize = 1024` (`s101`) | The payload bytes in one packet. |
| `fn frame_checksum(bytes: &[u8]) -> u16` (`s101`) | Gives the CRC-16 (CCITT (International Telegraph and Telephone Consultative Committee), reflected, inverted) of a frame body. |
| `fn frame(body: &[u8]) -> Vec<u8>` (`s101`) | Gives one frame around `body` (slot … payload, not escaped). |
| `fn keepalive_request() -> Vec<u8>` (`s101`) | Gives a keep-alive request frame. |
| `fn keepalive_response() -> Vec<u8>` (`s101`) | Gives a keep-alive response frame. |
| `fn ember_frames(payload: &[u8]) -> Vec<Vec<u8>>` (`s101`) | Gives a Glow payload as frames: one packet, or first … last. |
| `enum Message` (`s101`) | A message read from the wire. |
| `struct Decoder` (`s101`) | Turns a byte stream into messages, and counts the errors in it. |
| `fn push(&mut self, bytes: &[u8]) -> Vec<Message>` (`s101`, `Decoder`) | Reads more bytes and gives each message that they complete. |
| `struct TapSource` (`tap`) | The live Tap as a tree source. |
| `const WALK_MAXIMUM: usize = 50_000` (`tester`) | The largest number of elements walked. |
| `const WALK_TIME: Duration = Duration::from_secs(90)` (`tester`) | The longest time of a walk. |
| `const ANSWER_TIME: Duration = Duration::from_secs(5)` (`tester`) | A directory that has no answer in this time is late. |
| `enum Grade` (`tester`) | The result of a check. |
| `struct Check` (`tester`) | One check: its name, its grade and the detail. |
| `fn run(typed_address: &str) -> (Vec<Check>, BTreeMap<Vec<u32>, Element>)` (`tester`) | Tests the provider at `typed_address`. |
| `fn check_tree(tree: &BTreeMap<Vec<u32>, Element>) -> Vec<Check>` (`tester`) | Gives the checks of a walked tree: numbers, parameters, matrices and functions. |
| `fn start(typed_address: &str) -> Result<(), String>` (`tester`) | Tests `typed_address` in a thread (one test at a time). |
| `fn status() -> JsonValue` (`tester`) | Gives the last test for GET /api/ember, with a verdict (running, fail, warn, pass). |
| `const TREE: &str = "WBS Ember tree"` (`tree`) | The name of the tree. |
| `fn clean(name: &str) -> bool` (`tree`) | True when `name` does not have the unsaid word. |
| `fn scrub(json_value: JsonValue) -> JsonValue` (`tree`) | Gives a JSON (JavaScript Object Notation) value without each key, string and entry that has the unsaid word. |
| `struct Module` (`tree`) | One module as the tree sees it: its IS-12 identity, endpoints and parameters. |
| `trait Source: Send + Sync` (`tree`) | What the tree asks of the Tap. |
| `type Wrote = Result<Vec<Element>, String>` (`tree`) | What a write did: the elements changed (to send to each consumer), or why not. |
| `struct Tree<'a>` (`tree`) | The tree of one consumer session, over a source, with its caches. |
| `fn new(source: &'a dyn Source) -> Tree<'a>` (`tree`, `Tree`) | Gives a tree over `source` with empty caches. |
| `fn element(&self, path: &[u32]) -> Option<Element>` (`tree`, `Tree`) | Gives the element at `path` (without its children). |
| `fn children(&self, path: &[u32]) -> Option<Vec<Element>>` (`tree`, `Tree`) | Gives what GetDirectory on `path` answers: its children (for the root: the one node of the tree). |
| `fn set(&self, path: &[u32], value: &Value) -> Wrote` (`tree`, `Tree`) | Sets the parameter at `path` to `value` for a consumer. |
| `fn momentary_key(&self, path: &[u32]) -> Option<String>` (`tree`, `Tree`) | Gives the path of the hold-to-talk key (a momentary parameter) at `path`, or None. |
| `fn release(&self, key: &str, path: &[u32]) -> Wrote` (`tree`, `Tree`) | Releases the momentary key `key` at `path`. |
| `fn connect(&self, path: &[u32], connections: &[Connection]) -> Wrote` (`tree`, `Tree`) | Changes the router's connections for a consumer (absolute, connect, disconnect). |
| `fn invoke(&self, path: &[u32], arguments: &[Value]) -> Result<Vec<Value>, String>` (`tree`, `Tree`) | Invokes the function at `path` for a consumer: an action, or an API block's Post(). |
| `fn sorted_clean(mut modules: Vec<Module>) -> Vec<Module>` (`tree`) | Gives the modules as the tree wants them: sorted by name, without the unsaid word. |
| `enum Ask` (`viewer`) | A write that the face asks for: a set, a connection change or an invocation. |
| `fn parse_path(text: &str) -> Option<Vec<u32>>` (`viewer`) | Reads a path "1.2.3" or "1/2/3" (empty: the root; None: not numbers). |
| `fn want(typed_address: &str, expand: &[Vec<u32>])` (`viewer`) | Opens `typed_address` (a new viewer thread when it is another provider) and walks the `expand` paths. |
| `fn keep(typed_address: &str)` (`viewer`) | Keeps `typed_address` open (with the paths that it has open) for a write. |
| `fn ask(request: Ask) -> Result<(), String>` (`viewer`) | Sends a write to the viewer thread. |
| `fn status(typed_address: Option<&str>) -> JsonValue` (`viewer`) | Gives the open provider for GET /api/ember: the elements under the root and under each expanded node. |
| `fn facts() -> (bool, usize)` (`viewer`) | Gives (a provider is live, the number of elements known). |
| `const SERVICE: &str = "_ember._tcp.local."` | The Bonjour service type of Ember+. |
| `fn port() -> u16` | Gives the TCP port of the WBS Ember tree: WBS_EMBER_PORT, else 9000. |
| `fn quiet() -> bool` | True when the tree must not be announced and must serve this machine only: the install profile announces nothing, or a dry run (WBS_EMBER_LIVE=1 announces all the same). |
| `fn serving() -> Option<(u16, bool)>` | Gives (port, this machine only) while the tree is served. |
| `fn port_taken() -> bool` | True while the port is taken by another program. |
| `fn start()` | Binds and serves the WBS Ember tree, announces it, and starts the Bonjour finder. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Gives the devices for GET /api/plugins: the provider and the viewer, with counters only. |
| `fn status(query: &str) -> Value` | Gives the reply of GET /api/ember. |
| `fn control(body: &Map<String, Value>) -> Result<Value, String>` | Applies POST /api/ember: control, advertise, add, remove, test, set, connect or invoke. |

</details>

### Face

| Export | File | What it is |
|---|---|---|
| `class EmberView` | [web/index.ts](web/index.ts) | The view of the EMBER+ tab. |

`data-*` handles (the code looks for them): `data-does`, `data-em`, `data-em-act`, `data-em-addr`, `data-em-arg`, `data-em-checks`, `data-em-list`, `data-em-mode`, `data-em-msg`, `data-em-open`, `data-em-path`, `data-em-props`, `data-em-rm`, `data-em-set`, `data-em-title`, `data-em-tree`, `data-em-verdict`, `data-em-xp`, `data-em-xs`, `data-em-xt`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-rack-break`, `data-rack-group`, `data-rack-units`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-ember` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/Ember-Plus.WBSps.ca`. It builds there, and alone in a clone of this repository. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-ember = { path = "../../Ember-Plus.WBSps.ca/rust" }
```

The example [rust/src/lib.rs](rust/src/lib.rs):

```rust
// Write one parameter as Ember+ bytes, and read it back. No network, no Tap.
use wbs_ember::glow::{decode, elements, Element, Item, Kind, Value};
use wbs_ember::s101::{ember_frames, Decoder, Message};

let mut gain = Element::new(Kind::Parameter, [1, 2, 3].to_vec(), "gain").described("Gain in dB");
gain.parameter_to_change().unwrap().value = Some(Value::Real(-6.0));
let wire = ember_frames(&elements(&[gain])).concat(); // send these bytes over TCP (Transmission Control Protocol)

for message in Decoder::default().push(&wire) {
    let Message::Ember(payload) = message else { continue };
    let Item::Element(element) = &decode(&payload).unwrap().items[0] else { panic!("not an element") };
    assert_eq!((element.path.as_slice(), &element.parameter().unwrap().value), (&[1, 2, 3][..], &Some(Value::Real(-6.0))));
}
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-ember

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

The crate builds alone, in a clone of this repository: Cargo gets the shared crates from Ward-Beck-Module-Core. The
crate is also a member of the Tap's workspace. In a crate of that workspace, add this line. The example above then
builds there.

```toml
wbs-ember.workspace = true
```

Build and test it alone: `cargo test --locked --manifest-path rust/Cargo.toml`. In the Tap: `cargo test -p wbs-ember`. The test compiles and runs the example (it is in
`rust/src/lib.rs`).

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-ember` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `Ember-Plus.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/views/discovery-view.ts`):

  ```ts
  import { EmberView } from '../../Ember-Plus.WBSps.ca/web';
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

- **The wire format alone**: `ber`, `s101` and `glow` need no Tap. Use them to read or write Ember+ in another program.
- **A consumer**: `connection::ConsumerConnection` opens a provider, walks it, sets a value, connects a crosspoint and invokes a function.
- **A check**: `tester::run("host:port")` walks a provider and gives the list of checks.
- **A provider of your own tree**: write a `tree::Source` and give it to `provider::serve`.
- **In a Tap**: the host calls `wbs_ember::plug()`. This adds `/api/ember`.

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs Ember-Plus.WBSps.ca
```
<!-- /made:test -->

## MIDI 2.0

The draft profile is in [`midi/README.md`](midi/README.md) and `midi/profile.json` (plugin `ember`). It publishes no parameter.
Both files are generated: do not edit them by hand.

## Install

The Audio Tap includes the plugin, and the XTM includes the face. There is no separate install step.

## Transmitter: the WBS Ember tree

The transmitter is an Ember+ provider (Glow DTD 2.50 over S101, TCP) on **:9000** (`WBS_EMBER_PORT`). While the
install profile announces, it serves each interface and announces itself on Bonjour as `_ember._tcp`. Else, it serves
this machine only (127.0.0.1). The provider builds the tree from the Tap as it is when a consumer asks:

| Path | Element | What |
|---|---|---|
| `1` | node **WBS Ember tree** | the Tap |
| `1.1` | node `identity` | product, host, version, port, control |
| `1.2` | node `NMOS-IS-12` | one node for each Tap module: its **NMOS IS-12 device** |
| `1.2.m.2` | node `DeviceManager` | module, uuid, serial, version, href (its IS-12 control), ncVersion |
| `1.2.m.3` | node `ClassManager` | the control classes that it uses |
| `1.2.m.<oid>` | node (`WbsApiEndpoint`) | an API block: `path`, `methods`, `value` (what GET answers), function `Post(body)` |
| `1.2.m.<oid>` | parameter (`Wbs*Parameter`) | a module parameter: boolean, real (range, step, unit), enum, string. An action is the function `Fire()`. |
| `1.3` | node `connections` | |
| `1.3.1` | matrix `router` | nToN: targets = the router's 44 destinations (RTR 1-12, INS CH 1-24, INS SG 1-8), sources = the MXL flows, connections = the routes |
| `1.3.2` | node `names` | the matrix's labels: `1` targets, `2` sources |

- The oids are the oids that the module's own IS-12 control gives its objects (`wbs_is12::model`). Thus the same
  object has the same number in both.
- The provider reads a directory that a consumer asked for (or a subscription) again each 1 s while the consumer stays
  connected. It sends only what changed. A write goes to each consumer at once.
- **CONTROL** is on by default (a choice saved in `ember.json` wins). While it is off, a set gets the value as it is, an invocation fails, and a
  connection is refused. While it is on, each write goes through the module's own POST.
- **Hold-to-talk keys** (a momentary parameter, such as a COMS TALK key) are released when the connection that pressed
  one closes, unless another consumer holds it too. While a consumer holds one, the provider sends it a keep-alive
  request each second and closes it after 3 seconds of silence, so that a dropped link leaves no microphone open. A
  consumer can release its own key also with CONTROL off.
- The tree leaves out each module, path, label and value with one broadcaster's name (user, 2026-12-12: "BE SURE to
  not use the name CBC in this transmitter and ember receiver"; `tree::clean`, `tree::scrub`). A test walks the
  whole tree and checks that.

## Receiver: an Ember+ viewer

- Providers: this Tap's tree, the providers heard on Bonjour (`_ember._tcp`), and the providers added by hand
  (`host:port`; the default port is 9000).
- One provider is open at a time. It stays open while the face asks for it. The viewer walks only the nodes that are
  opened. It shows the fields of each element and sets parameters (an enum by its name). It invokes functions and
  shows their results. It shows a matrix as a crosspoint grid with its labels, and connects or disconnects each
  crosspoint.
- The viewer sends a keep-alive each 5 s, and answers the provider's keep-alives.

## Tester

TEST walks the whole tree of the open provider on a connection of its own and checks it. It is read only: it sets
nothing. Each check is a lamp: green pass, yellow warn, red fail.

| Check | Passes when |
|---|---|
| connect | the TCP connection opens (time) |
| keep-alive | a keep-alive request is answered (time) |
| root | GetDirectory on the root is answered with elements |
| framing | the CRC of each S101 frame is good, and no frame is broken (multi-packet messages counted) |
| decode | each message decodes as Glow |
| walk | the GetDirectory of each node and matrix is answered (elements, nodes, slowest answer) |
| numbers | each element has an identifier, unique among its siblings |
| parameters | each value is of its declared type, the value of an enum is one of its entries, min ≤ value ≤ max |
| matrices | targets and sources as counted; each connection is between a target and sources that it lists; the base paths of the labels are in the tree |
| functions | arguments and results are described |

## Files

| File | Job |
|---|---|
| `rust/src/lib.rs` | The port, the start, the devices list and `GET`/`POST /api/ember` |
| `rust/src/store.rs` | The shared state, `ember.json` and the events |
| `rust/src/bonjour.rs` | The announcement of the tree and the finder of other providers |
| `rust/src/provider.rs` | The provider on TCP: one thread for each consumer, the watch and the broadcast of writes |
| `rust/src/tree.rs` | The layout of the WBS Ember tree and its writes, over a `Source` |
| `rust/src/tap.rs` | The live Tap as the tree's `Source` (plugins, routes, parameters) |
| `rust/src/viewer.rs` | The Ember+ viewer: one open provider, its walk and its writes |
| `rust/src/tester.rs` | The tester: the walk of a whole tree and its checks |
| `rust/src/connection.rs` | One consumer connection (for the viewer and the tester) |
| `rust/src/glow.rs` | Glow, the Ember+ DTD: elements and commands, written and read |
| `rust/src/s101.rs` | S101, the framing of Ember+ over TCP |
| `rust/src/ber.rs` | BER, the part that Ember+ uses |
| `rust/src/plugin.rs` | The plugin for the Tap host: the route, the devices and the start |
| `rust/src/wire_tests.rs` | The tests over a socket: a recorded reply, the tester, a consumer's writes, a live tree |
| `rust/build.rs` | Writes the plugin's endpoint catalogue |
| `rust/tests/fixtures/getdir-root-reply.hex` | A root GetDirectory reply recorded from another provider |
| `web/index.ts` | The face (E9000): EMBER+ NODE, PROVIDERS, VIEWER and TEST |
| `web/ember.css` | The face's styles |
| `module.json` | The cards of the four modules: what each is, its engine and its guide |
| `test/module-test.json` | The checks for `tools/module-test.mjs` (see [TEST.md](TEST.md)) |

Ember+ mirrors the IS-12 device tree, and adds no state of its own to it. It reads the tree from the library
`wbs-nmos-model` (the Tap's `utils/nmos-model`), the same one that the IS-12 plugin serves. It does not depend on the
IS-12 plugin (the Tap's `host/tests/modular.rs`: a plugin depends only on libraries).

The BER, S101 and Glow code is written here, in Rust. A root GetDirectory reply recorded from another provider
(APK.plugin.protocol.EMBER, MIT) is a test
vector in `rust/tests/fixtures/`.

Where it is mounted:

- Tap: `modules/Ember-Plus.WBSps.ca` (`rust/` is a workspace member; the host calls `wbs_ember::plug()`).
- XTM: `Ember-Plus.WBSps.ca/`. `EmberView` mounts in `src/views/discovery-view.ts` (bucket page "EMBER+").
  `css/xtm.css` imports `web/ember.css`.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Licensed under the Apache License 2.0 (see LICENSE and NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
Ward-Beck Systems is a trademark.
