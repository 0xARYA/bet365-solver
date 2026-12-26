# bet365-solver

bet365's pages add an encrypted header, `X-Net-Sync-Term`, to their requests. It is computed by
an obfuscated script that fingerprints the browser. This computes the same header in Rust,
without running the script, for the sportsbook, the members area and the casino login.

It also returns `X-Request-Id`, a random ID per page load, on the requests that carry one.

## Example

```rust
let device = Device::new(profile);

// For each page you open
let page = Page::read(url, &html, &cookies)?;

let config = client.get(page.config_url()).send()?.text()?;
let script = client.get(page.script_url()).send()?.text()?;

let build = Build::from_script(&script)?;
let mut session = page.open(build, device, &config)?;

// Before each request
let headers = session.headers(Request::new(url).body(&body))?;
```

To get a `profile`, open the browser you want to appear as and paste `collect/profile.js` into
its console. Each part of the site keeps its own local storage, so run it once on the sportsbook,
once on the members area and once on the casino, and merge the `storage` each gives.

- Use `device.user_agent()` as your `User-Agent`. With a different one, login returns `200` with
  an empty body.
- Call `session.headers` once for each data request, just before you send it. The header counts
  requests, so the calls must be in the order the requests go out.
- Pick a time zone that fits your address. The site refuses `UTC`, `Etc/Unknown` and
  `Europe/Moscow`.
- A session covers one page load. After a reload or a login, read the new page and open a new
  session.
- Save `device.storage()` between runs and put a clone back in `Profile::storage`, or the site
  sees a fresh browser each time and its install id changes. The account count (`i_u`) is yours
  to keep: it grows only when a new account logs in, not on every load.
- A `Build` stays valid until `page.script_url()` changes, so cache it by that URL.

`cargo doc -p solver --open` covers clicks, navigation, tabs, the visitor's position and the STUN check.

## How it works

### The virtual machine

The site does not ship its algorithm as JavaScript. It ships an interpreter, written in
JavaScript, and the algorithm as base64 bytecode for it. The machine has up to 256 registers, no
operand stack and 39 opcodes. Even its instruction pointer is a register:

```js
while (registers[IP] < bytecode.length) handlers[bytecode[registers[IP]++]]();
```

An instruction is an opcode followed by its operands, one byte for each register:

```text
50 0a 08 09    xor r10, r8, r9    r10 = r8 ^ r9
```

Each script has the same 39 operations under its own numbering:

| | Casino | Members | Sportsbook |
| --- | --- | --- | --- |
| Opcode of `xor` | `0x34` | `0x85` | `0x50` |
| Instruction pointer | `r245` | `r25` | `r196` |
| XOR key of its strings | `0x26` | `0x02` | `0x60` |
| Instructions | 4,518 | 5,129 | 7,496 |

So `extractor` identifies each handler by what its code does to the registers, never by its
number.

Calls hide a trap. A callee gets a copy of the caller's registers, and a return copies back only
those it marks as shared. The result is written first and the shared registers over it, so
`x = f(x)` can silently do nothing. The sportsbook has such a bug: it means to cut long
lists of push topics to 1,023 characters, but sends them whole. The solver has to do the same.

### From bytecode to headers

```mermaid
flowchart LR
    script([script]) --> extractor -->|bytecode, opcodes| disassembler
    disassembler -->|instructions| analyzer
    analyzer -->|variables| builds -->|key, tables, constants| solver --> headers([headers])
    analyzer -->|variables| lifter -->|expressions| decompiler --> js([readable JavaScript])
```

The lower route is how we read the algorithm, which `solver` implements in Rust. The upper route
handles a new script, in 1 to 4 ms.

Values such as the encryption key can change with each new script, so `builds` looks for the code
that uses them and reads them from there. Code that changes elsewhere goes unnoticed, so check the
first headers of a new script against the site.

### The header

```text
base64 ┬ prefix     4 bytes, fixed in the script
       ├ filler     from the page's configuration; fixed for the casino
       ├ counter    16 bytes: FNV-1a of the time, a random seed and an index, four times
       └ payload    AES-128-CTR, key fixed in the script
```

The encryption hides little. The key is the same for every visitor and the counter is sent along
unencrypted, so anyone who finds the key in the script can decrypt a header.

Inside is a list of fields:

```text
┌─────────────┬──────┬──────────────────────┬───────┐
│ name length │ name │ value length, 16 bit │ value │
└─────────────┴──────┴──────────────────────┴───────┘
```

Decrypted, a sportsbook header looks like this (shortened, with made-up values):

```text
b     1203944817              random seed, drawn once per page load
d     1798265364187           time on the server's clock
u     /some/path?x=1          address of the request
w     2750148017              hash of the body
l     51.5~-0.1               position, if logged in and shared
s     3F9A…                   session cookie
q     0                       flags: other tabs, no STUN answer
r     0                       flags: automation, tampering, betting tools, request rate
p     3405691582              seal over b, d, q, r and the time zone
f                             the page and the device
├ i_r    12                   requests so far
├ i_cl   3                    clicks so far
├ i_bt   4200                 ms from picking a bet to placing it
├ p      ~ https://…/a.js     scripts on the page
├ cc     9b74c989…            hash of 38 system colours
├ i_ca   97123019             hash of a canvas drawing
├ i_sw   1920                 screen width
└ i_hc   8                    processor cores
```

The seal ties those fields together, so the server can tell if one was changed alone.

The flags go further than `navigator.webdriver`. The script wraps `querySelector` and its
relatives, and raises a flag when a selector mentions words such as `odds`, `stake` or `login`.

On the sportsbook the browser also queries a STUN server of the site. The address in its answer
is made up and holds the current time, and the script sends it back in the payload.

## CLI

```sh
cargo run --release -p cli -- <command> <script.js> <output>
```

| Command | Output |
| --- | --- |
| `disassemble` | Assembly listing of the bytecode |
| `decompile` | Readable JavaScript |
| `runnable` | JavaScript that can run in place of the original script |

`<script.js>` is the script as downloaded.

## Development

```sh
cargo test     # needs nothing else
cargo verify   # compares with the real scripts; needs Node and captures/
```

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
