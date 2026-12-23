# The library

Made from the comments in `lib/` by `docs/library.py`. `x.f(y)` is the same as `f(x, y)`.

- [Always there](#always-there): No import needed.
- [std:files](#stdfiles): Folders, and raw input and output.
- [std:json](#stdjson): Reading, changing and writing JSON.
- [std:system](#stdsystem): Web requests, other programs and the clock. Includes `std:files`.
- [std:secret](#stdsecret): Random bytes and hidden input.
- [std:crypto](#stdcrypto): Hashes and encryption. Not audited; do not protect anything serious with it.
- [std:sha1](#stdsha1): SHA-1, for checksums only.
- [std:zip](#stdzip): Reading and writing zip files.
- [std:unicode](#stdunicode): Normal forms of text.
- [std:ffi](#stdffi): Working with C and shared libraries.
- [std:window](#stdwindow): One window that the program draws itself. Windows only.
- [std:vault64](#stdvault64): Encrypting text with a password.

## Always there

No import needed.

| | |
|---|---|
| `choice Option<T> { None, Some(T) }` |  |
| `choice Result<T, E> { Ok(T), Err(E) }` |  |
| `vow print(text: String) uses Console` |  |
| `vow eprint(text: String) uses Console` |  |
| `vow read_line_into(line: edit String) -> Bool uses Console` |  |
| `vow read_file_into(path: String, out: edit String) -> Bool uses File` |  |
| `vow write_file_raw(path: String, text: String) -> Bool uses File` |  |
| `vow args() -> List<String> uses Env` |  |
| `vow exit(code: Int) -> Never uses Env` |  |
| `vow now_ns() -> Int uses Clock` |  |
| `vow sleep(milliseconds: Int) uses Clock` |  |
| `vow wait<T>(task: take Task<T>) -> T uses Thread` | Waits for a task and returns its result. |
| `vow channel<T>(capacity: Int) -> Channel<T> uses Thread` | A queue shared between threads. `.clone()` gives another handle to it. |
| `vow send<T>(channel: Channel<T>, value: take T) uses Thread` | Waits while the channel is full. Panics if it is closed. |
| `vow receive<T>(channel: Channel<T>) -> Option<T> uses Thread` | Waits for a value; `None` once the channel is closed and empty. |
| `vow close<T>(channel: Channel<T>) uses Thread` |  |
| `vow try_receive<T>(channel: Channel<T>) -> Option<T> uses Thread` | Takes a value if one is there, without waiting. |
| `vow thread_count() -> Int uses Thread` | How many threads a parallel loop uses. Set VOW_THREADS to change it. |
| `vow remove_file(path: String) -> Bool uses File` |  |
| `vow file_exists(path: String) -> Bool uses File` |  |
| `vow env_into(name: String, out: edit String) -> Bool uses Env` |  |
| `vow set_env(name: String, value: String) uses Env` |  |
| `vow is_windows() -> Bool uses Env` |  |
| `vow process_id() -> Int uses Env` |  |
| `vow run_command(command: List<String>) -> Int uses Process` | Runs a program (its name comes first) and returns its exit code, or -1. |
| `vow env(name: String) -> Option<String> uses Env` |  |
| `vow read_line() -> Option<String> uses Console` |  |
| `vow read_file(path: String) -> Result<String, String> uses File` |  |
| `vow write_file(path: String, text: String) -> Result<Unit, String> uses File` |  |
| `vow unit()` |  |
| `vow clone<T>(value: T) -> T` |  |
| `vow hash<T>(value: T) -> U64` |  |
| `vow replace<T>(place: edit T, value: take T) -> T` |  |
| `vow box<T>(value: take T) -> Box<T>` |  |
| `vow unbox<T>(value: take Box<T>) -> T` |  |
| `vow panic(message: String) -> Never` |  |
| `vow assert(condition: Bool, message: String)` |  |
| `vow is_some<T>(option: Option<T>) -> Bool` |  |
| `vow unwrap_or<T>(option: take Option<T>, other: take T) -> T` |  |
| `pact Ordered` | Types with an order. This is what makes `<`, `<=`, `>` and `>=` work. |
| `vow min<T: Ordered>(a: T, b: T) -> T` |  |
| `vow max<T: Ordered>(a: T, b: T) -> T` |  |
| `vow sqrt(x: Float) -> Float` |  |
| `vow floor(x: Float) -> Float` |  |
| `vow sin(x: Float) -> Float` |  |
| `vow cos(x: Float) -> Float` |  |
| `vow pow(x: Float, y: Float) -> Float` |  |
| `vow to_single(x: Float) -> Float` | Rounded to what 32 bits can hold. |
| `vow remainder(x: Float, y: Float) -> Float` | What is left of `x` after taking `y` from it as often as fits. |
| `vow bits_float(bits: Int) -> Float` | The number that these 64 bits stand for. |
| `vow abs(x: Int) -> Int` |  |
| `vow abs(x: Float) -> Float` |  |
| `vow len(text: String) -> Int` |  |
| `vow byte_at(text: String, index: Int) -> U8` |  |
| `vow push(text: edit String, byte: U8)` |  |
| `vow slice(text: String, start: Int, end: Int) -> String` |  |
| `vow clear(text: edit String)` |  |
| `vow parse_float_into(text: String, out: edit Float) -> Bool` |  |
| `vow is_digit(b: U8) -> Bool` |  |
| `vow is_space(b: U8) -> Bool` |  |
| `vow is_alpha(b: U8) -> Bool` |  |
| `vow parse_float(text: String) -> Option<Float>` |  |
| `vow parse_int(text: String) -> Option<Int>` |  |
| `vow find(text: String, part: String, from: Int) -> Option<Int>` |  |
| `vow contains(text: String, part: String) -> Bool` |  |
| `vow starts_with(text: String, part: String) -> Bool` |  |
| `vow has_at(text: String, index: Int, part: String) -> Bool` | Whether `part` occurs in `text` exactly at `index`. |
| `vow replace_all(text: String, from: String, to: String) -> String` |  |
| `vow split(text: String, separator: String) -> List<String>` |  |
| `vow trim(text: String) -> String` |  |
| `vow join(parts: List<String>, separator: String) -> String` |  |
| `vow len<T>(list: List<T>) -> Int` |  |
| `vow push<T>(list: edit List<T>, value: take T)` |  |
| `vow take_last<T>(list: edit List<T>) -> T` |  |
| `vow swap<T>(list: edit List<T>, i: Int, j: Int)` |  |
| `vow reserve<T>(list: edit List<T>, extra: Int)` |  |
| `vow clear<T>(list: edit List<T>)` |  |
| `vow pop<T>(list: edit List<T>) -> Option<T>` |  |
| `vow swap_remove<T>(list: edit List<T>, i: Int) -> T` | Removes element `i`, moving the last element into its place. |
| `vow remove<T>(list: edit List<T>, i: Int) -> T` | Removes element `i`, keeping the order of the rest. |
| `vow filled<T>(count: Int, value: T) -> List<T>` |  |
| `vow contains<T>(list: List<T>, value: T) -> Bool` |  |
| `vow reverse<T>(list: edit List<T>)` |  |
| `vow is_sorted<T: Ordered>(list: List<T>) -> Bool` |  |
| `vow each<T>(list: List<T>, f: edit vow(T))` |  |
| `vow map<T, U>(list: List<T>, f: vow(T) -> U) -> List<U>` |  |
| `vow filter<T>(list: List<T>, keep: vow(T) -> Bool) -> List<T>` |  |
| `vow fold<T, A>(list: List<T>, start: take A, f: vow(take A, T) -> A) -> A` | Combines all elements, starting from `start`. |
| `vow any<T>(list: List<T>, f: vow(T) -> Bool) -> Bool` |  |
| `vow all<T>(list: List<T>, f: vow(T) -> Bool) -> Bool` |  |
| `vow position<T>(list: List<T>, f: vow(T) -> Bool) -> Option<Int>` | Index of the first element for which `f` is true. |
| `vow sort<T: Ordered>(list: edit List<T>)` | Sorts from lowest to highest. Equal elements may change places. |
| `vow sort_by<T>(list: edit List<T>, before: vow(T, T) -> Bool)` | Sorts so that an element for which `before(a, b)` is true ends up before `b`. Elements that tie may change places. |
| `vow sort_range<T>(list: edit List<T>, from: Int, to: Int, depth: Int, before: vow(T, T) -> Bool)` | Quicksort, switching to heap sort if the splits stay uneven for too long, and to insertion sort for short ranges. |
| `vow heap_sort<T>(list: edit List<T>, from: Int, to: Int, before: vow(T, T) -> Bool)` |  |
| `vow sift_down<T>(list: edit List<T>, from: Int, start: Int, end: Int, before: vow(T, T) -> Bool)` |  |
| `vow parallel_map<T, U>(list: List<T>, f: vow(T) -> U) -> List<U> uses Thread` | `map` spread across the cores. |
| `vow map<T, U>(option: take Option<T>, f: vow(take T) -> U) -> Option<U>` |  |
| `record Map<K, V>` |  |
| `vow new_map<K, V>() -> Map<K, V>` |  |
| `vow len<K, V>(map: Map<K, V>) -> Int` |  |
| `vow map_slot(slots: List<Int>, h: U64) -> Int` |  |
| `vow index_of<K, V>(map: Map<K, V>, key: K) -> Option<Int>` | Position of `key` in `map.keys`, usable to update `map.values[i]` in place. |
| `vow contains<K, V>(map: Map<K, V>, key: K) -> Bool` |  |
| `vow get<K, V>(map: Map<K, V>, key: K) -> Option<V>` |  |
| `vow insert<K, V>(map: edit Map<K, V>, key: take K, value: take V)` |  |
| `vow map_place(slots: edit List<Int>, h: U64, index: Int)` |  |

## std:files

Folders, and raw input and output.

| | |
|---|---|
| `vow make_dir_raw(path: String) -> Bool uses File` | Makes one folder. True if it is there afterwards. |
| `vow remove_dir_raw(path: String) -> Bool uses File` | Removes an empty folder, or a link to one. |
| `vow move_file(from: String, to: String) -> Bool uses File` | Renames a file or folder, replacing `to` if it is a file that exists. |
| `vow file_size(path: String) -> Int uses File` | Size in bytes, or -1 if there is no such file. |
| `vow folder_exists(path: String) -> Bool uses File` |  |
| `vow make_writable(path: String) uses File` | Lets a file be changed or deleted that Windows marks as read-only. |
| `vow list_dir_into(path: String, out: edit String) -> Bool uses File` |  |
| `vow platform() -> String` | What this program was built for, such as `windows-x86_64`, `linux-x86_64` or `macos-aarch64`. |
| `vow read_bytes_into(count: Int, out: edit String) -> Bool uses Console` | Adds exactly `count` bytes of input to `out`. False if there are fewer. |
| `vow write_text(text: String) uses Console` | Prints without a new line, and at once. |
| `vow make_dirs(path: String) uses File` | Makes a folder and the ones above it. |
| `vow list_dir(path: String) -> List<String> uses File` | What is in a folder; names of folders end in `/`. |
| `vow remove_dirs(path: String) uses File` | Removes a folder and what is in it. Links are removed, not followed. |
| `vow folder_of(path: String) -> String` | The part of a path before the last slash, or "". |
| `vow save_file(path: String, text: String) -> Result<Unit, String> uses File, Env` | Writes a file, and makes its folder, so that a crash leaves either the old or the new one. |

## std:json

Reading, changing and writing JSON.

| | |
|---|---|
| `choice Json` |  |
| `record Member { name: String, value: Json }` |  |
| `record JsonReader { text: String, at: Int, depth: Int }` |  |
| `vow parse_json(text: String) -> Result<Json, String>` |  |
| `vow json_peek(r: JsonReader) -> U8` |  |
| `vow json_space(r: edit JsonReader)` |  |
| `vow json_word(r: edit JsonReader, word: String, value: take Json) -> Result<Json, String>` |  |
| `vow json_value(r: edit JsonReader) -> Result<Json, String>` |  |
| `vow json_group(r: edit JsonReader, list: Bool) -> Result<Json, String>` |  |
| `vow json_string(r: edit JsonReader) -> Result<String, String>` |  |
| `vow json_hex(r: edit JsonReader) -> Result<Int, String>` |  |
| `vow push_char(out: edit String, code: Int)` | Adds a character as UTF-8. |
| `vow at(j: Json, name: String) -> Json` | A member of an object, or `Null`. |
| `vow has(j: Json, name: String) -> Bool` | Whether an object has this member. |
| `vow text(j: Json) -> String` | The text in it, or "". |
| `vow text_at(j: Json, name: String) -> String` |  |
| `vow number(j: Json) -> Int` |  |
| `vow truth(j: Json) -> Bool` |  |
| `vow items(j: Json) -> List<Json>` |  |
| `vow set(j: edit Json, name: String, value: take Json)` | Changes or adds a member. |
| `vow object(ms: take List<Member>) -> Json` |  |
| `vow field(name: String, value: String) -> Member` |  |
| `vow show_json(j: Json) -> String` |  |
| `vow write_json(j: Json, out: edit String, nl: String)` | `nl` is a line break plus the indent. |
| `vow quote_json(s: String, out: edit String)` |  |

## std:system

Web requests, other programs and the clock. Includes `std:files`.

| | |
|---|---|
| `vow now_unix() -> Int uses Clock` | Seconds since 1970. |
| `vow http_into(method: String, url: String, headers: String, body: String, out: edit String) -> Int uses Network` | Sends one request and adds the answer to `out`. Returns the HTTP status, or 0 if there was no complete answer. Only HTTPS, except to 127.0.0.1. `headers` holds lines such as "Accept: text/plain", ended by "\r\n". |
| `record Reply { status: Int, body: String }` |  |
| `vow request(method: String, url: String, headers: String, body: String) -> Reply uses Network` |  |
| `vow protect_into(text: String, out: edit String) -> Bool uses File` | Encrypts text so that only this Windows user can read it back. Always false on other systems. |
| `vow unprotect_into(text: String, out: edit String) -> Bool uses File` |  |
| `vow shell_open(target: String) -> Bool uses Process` |  |
| `vow open_page(url: String) -> Bool uses Process` | Opens a web page in the browser. |
| `vow start_process(command: List<String>, folder: String, log: String) -> Int uses Process` | Starts a program without waiting for it; its output goes to the file `log`. Returns a handle for `exit_code`, or 0 if it could not start. |
| `vow exit_code(process: Int) -> Int uses Process` | How the program ended, or -1 while it still runs. |
| `vow lower(s: String) -> String` | ASCII capitals as small letters. |

## std:secret

Random bytes and hidden input.

| | |
|---|---|
| `vow random_bytes_into(count: Int, out: edit String) -> Bool uses Env` | Adds `count` unpredictable bytes from the operating system. |
| `vow random_below(limit: Int) -> Int uses Env` | A number from 0 up to but not including `limit`, all equally likely. |
| `vow ask_hidden_into(label: String, out: edit String) -> Bool uses Console` | Asks in the terminal without showing what is typed. False without a terminal. |
| `vow program_path_into(out: edit String) -> Bool uses Env` | Where the running program is. |
| `vow write_program(path: String, data: String) -> Bool uses File` | Creates a program file that only this user can use. Fails if it exists. |
| `vow run_guarded(command: List<String>) -> Int uses Process` | Like `run_command`, but Ctrl+C stops only the other program, not this one. |

## std:crypto

Hashes and encryption. Not audited; do not protect anything serious with it.

| | |
|---|---|
| `vow same_bytes(a: String, b: String) -> Bool` | Compares without stopping at the first difference. |
| `vow scrypt(password: String, salt: String, log_n: Int, r: Int, p: Int, size: Int) -> String` | A slow key from a password. Uses 128 * r * 2^log_n bytes of memory. |
| `vow salsa20_8(x: edit List<U32>, b: List<U32>, at: Int)` | x = Salsa20/8(x ^ b[at..at + 16]) |
| `vow shake256(text: String, size: Int) -> String` | `size` endless-looking bytes that depend on `text`. |
| `vow pick_word(sbox: List<U32>, a: U32, b: U32, c: U32, d: U32) -> U32` | Looks up one byte of each word, from the highest byte to the lowest. |
| `vow aes_block(aes: Aes, s: edit List<U32>)` | Encrypts the four words of one block. |
| `vow gcm_stream(aes: Aes, nonce: String, counter: U32, text: String) -> String` | The key stream for `text`, starting at block `counter`, mixed into it. |
| `vow aes_gcm_lock(key: String, nonce: String, extra: String, text: String) -> Locked` | Encrypts `text`. Never use the same key and nonce for two texts. `extra` is not encrypted, but it must be the same when decrypting. |
| `vow aes_gcm_unlock(key: String, nonce: String, extra: String, cipher: String, tag: String) -> Option<String>` | The text, or `None` if the key is wrong or anything was changed. |
| `vow from_base64url(text: String) -> Option<String>` | `None` for anything that `to_base64url` would not have written. |

## std:sha1

SHA-1, for checksums only.

| | |
|---|---|

## std:zip

Reading and writing zip files.

| | |
|---|---|
| `vow little(s: String, at: Int, n: Int) -> Int` | A little-endian number of `n` bytes, or -1 past the end. |
| `vow zip_file(zip: String, name: String) -> Option<String>` | The file `name` in a zip, or `None`. |
| `vow bits(b: edit Bits, n: Int) -> Int` | The next `n` bits, or -1 at the end. |
| `record Codes { counts: List<Int>, symbols: List<Int> }` | A Huffman code: how many codes have each length, and the symbols in order. |
| `vow symbol(b: edit Bits, c: Codes) -> Int` | The next symbol, or -1. |

## std:unicode

Normal forms of text.

| | |
|---|---|
| `vow characters(text: String) -> Option<List<Int>>` | The characters of a UTF-8 text, or `None` if it is not valid UTF-8. |
| `vow nfc(text: String) -> Option<String>` | The NFC form of a UTF-8 text, or `None` if it is not valid UTF-8. |

## std:ffi

Working with C and shared libraries.

| | |
|---|---|
| `vow pointer_to<T>(place: edit T) -> MutPtr<T>` | Where a variable is. Only valid while the variable exists and is not moved. |
| `vow data<T>(list: List<T>) -> Ptr<T>` | The first element. Only valid until the list grows, moves or goes away. |
| `unsafe builtin vow offset<T>(pointer: Ptr<T>, count: Int) -> Ptr<T>` | `count` elements further on, which must be in the same block of memory. |
| `vow size_of<T>(pointer: Ptr<T>) -> Int` | How C lays out what this points to; the pointer itself is not followed. |
| `unsafe builtin vow zeroed<T>() -> T` | A value whose bytes are all zero, as C code often starts with. That is fine for an `extern record`, number, pointer or `Array` of those, and wrong for anything that must never be empty, such as a `Box`. |
| `unsafe vow to_list<T>(pointer: Ptr<T>, count: Int) -> List<T> uses Foreign expects count >= 0` | Copies elements into a list of their own. |
| `vow allocate<T>(count: Int) -> MutPtr<T> uses Foreign` | Zeroed memory for `count` elements, from C's `calloc`. |
| `unsafe builtin vow free<T>(pointer: MutPtr<T>) uses Foreign` | Gives memory back to C's `free`. Nothing may use it afterwards. |
| `vow buffer<T>(count: Int) -> Handle<T> uses Foreign` | Zeroed memory that is given back by itself when the last copy of the handle goes, so it can neither leak nor be freed twice. |
| `unsafe builtin vow own<T>(pointer: MutPtr<T>, close: extern vow(MutPtr<T>)) -> Handle<T> uses Foreign` | Ties `pointer` to the C function that gives it back. That function runs once, when the last copy of the handle goes. |
| `vow pointer<T>(handle: Handle<T>) -> MutPtr<T>` | Only valid while a copy of the handle exists. |
| `vow owners<T>(handle: Handle<T>) -> Int` | How many copies of the handle there are. |
| `vow c_text(text: String) -> List<U8>` | Text as C wants it, ended by a zero. Pass it on with `data`. |
| `vow wide_text(text: String) -> List<U16>` | Text as Windows functions ending in `W` want it: UTF-16, ended by a zero. |
| `unsafe vow text_from(pointer: Ptr<U8>) -> String uses Foreign` | Copies text that ends with a zero. Null gives "". |
| `record Library { name: String, module: Handle<Module> }` | A loaded library. It stays loaded while any copy of this, or any `Symbol` from it, still exists. |
| `record Symbol<F> { call: F, library: Library }` | Something found in a library. Call a function as `symbol.call(...)`. |
| `vow open_library(path: String) -> Result<Library, String> uses Foreign` | Loads a .dll (or .so). A name without a folder is looked for beside the program and in Windows itself, not in the current folder. Loading runs the library's own start-up code, so only load what you trust. |
| `unsafe vow symbol<F>(library: Library, name: String) -> Result<Symbol<F>, String> uses Foreign` | Finds a function or variable. The type you ask for has to be the real one, which nothing can check, so this is unsafe: let add: Symbol<extern vow(I32, I32) -> I32> = unsafe { library.symbol("add")? } |
| `vow unload(library: take Library) -> Bool uses Foreign` | Lets go of a library. True if that unloaded it; false if a copy or a `Symbol` still needs it, in which case it goes with the last of those. |

## std:window

One window that the program draws itself. Windows only.

| | |
|---|---|
| `vow window_open(title: String, width: Int, height: Int, icon: String) -> Bool uses Window` | Opens the window; `icon` is a PNG. |
| `vow window_event(ms: Int, kind: edit Int, x: edit Int, y: edit Int, text: edit String) -> Bool uses Window` | Waits up to `ms` for something to happen. Kinds: 1 press, 2 release, 3 move, 4 wheel (in `y`), 5 typed `text`, 6 key (`x`, and `y` is 1 with Ctrl), 7 resized, 8 asked to close. |
| `vow frame_begin(width: edit Int, height: edit Int, color: Int) -> Bool uses Window` | Starts a picture of the whole window, filled with `color`. |
| `vow draw_clip(x: Int, y: Int, w: Int, h: Int) uses Window` | Limits drawing to a rectangle; a width of 0 lifts the limit. |
| `vow draw_text_raw(text: String, x: Int, y: Int, w: Int, h: Int, size: Int, bold: Bool, align: Int, wrap: Bool, color: Int) uses Window` | `align`: 0 left, 1 centre, 2 right. One line in the middle of the rectangle, or several from its top if `wrap`. |
| `vow load_image(data: String, most: Int) -> Int uses Window` | Decodes a PNG, JPEG or WebP; 0 if Windows cannot. One larger than `most` is shrunk to it, unless `most` is 0. |
| `vow draw_icon(image: Int, x: Int, y: Int, size: Int, radius: Int) uses Window` | Fills a square with round corners with a picture. |
| `vow draw_image(image: Int, x: Int, y: Int, w: Int, h: Int, sx: Int, sy: Int, sw: Int, sh: Int) uses Window` | Draws a picture, or the part of it at `sx, sy` if `sw` is above 0. |

## std:vault64

Encrypting text with a password.

| | |
|---|---|
| `vow layer_names() -> List<String>` | Recipes store positions in this list, so only ever add to the end. |
| `vow keyed_order(key: String, size: Int) -> List<Int>` | The numbers 0..size in a key-dependent order. |
| `vow rail_order(key: String, size: Int) -> List<Int>` | Zigzag reading order over a key-dependent number of rails. |
| `vow with_word(data: String, word: String, combine: vow(U8, U8) -> U8) -> String` | Combines each byte with a repeating secret word. |
| `vow domino(data: String, key: String) -> String` | Each byte changes every byte after it. |
| `vow random_recipe() -> List<Int> uses Env` | No layer repeats back to back. |
| `record Sealed { data: String, layers: List<String> }` | Encrypted bytes, and the names of the layers they went through. |
| `vow vault_seal(plain: String, password: String) -> Result<Sealed, String> uses Env` | Encrypts any bytes. The result starts with the salt, without a prefix. |
| `vow vault_encrypt(text: String, password: String) -> Result<Sealed, String> uses Env` | Turns text into a message that needs the password to read. |
| `vow vault_password(twice: Bool) -> Result<String, String> uses Console, Env` | The password from VAULT64_PASSWORD, or else asked for without showing it. |
