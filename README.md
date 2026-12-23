# OpenPlant

Aplikasi desktop UML & diagram native (alternatif StarUML / draw.io) yang ditulis penuh di Rust dengan GPUI.

Fokus: cepat, ringan, offline-first, dengan sinkronisasi dua arah PlantUML di kanvas sendiri — tanpa Electron atau web view. Render dan layout bisa memakai engine PlantUML resmi (Java + `plantuml.jar`, dipasang dari halaman setup).

![license](https://img.shields.io/badge/license-AGPL--3.0--or--later-blue)
![rust](https://img.shields.io/badge/built_with-Rust-orange)
![platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)

## Daftar Isi

- [Fitur](#fitur)
- [Persyaratan](#persyaratan)
- [Instalasi & Menjalankan](#instalasi--menjalankan)
- [Penggunaan](#penggunaan)
- [Format File](#format-file)
- [PlantUML Two-Way Sync](#plantuml-two-way-sync)
- [Generator AI](#generator-ai)
- [MCP Server](#mcp-server)
- [Shortcut](#shortcut)
- [Struktur Proyek](#struktur-proyek)
- [Roadmap](#roadmap)
- [Berkontribusi](#berkontribusi)
- [Lisensi](#lisensi)

## Fitur

- **Render PlantUML asli, tetap drag-and-drop** — setiap elemen digambar persis seperti output `plantuml.jar` (dipotong dari SVG-nya) tapi tetap bisa di-drag, di-resize, dan disambung di kanvas. Dirasterisasi ulang sesuai zoom × DPI layar, jadi tetap tajam saat zoom in maupun zoom out. Garis relasi (lengkungan, kepala panah, warna, posisi label) juga diambil dari PlantUML dan mengikuti shape saat digeser. Minimap interaktif.
- **Semua jenis diagram PlantUML** — Sequence, Activity, State, Timing (dan apa pun yang diterima PlantUML) disimpan sebagai teks apa adanya dan dirender penuh oleh PlantUML, dengan zoom (`Ctrl`+scroll) dan pan. Tidak ada baris yang dibuang.
- **Sequence diagram drag-and-drop** — diedit langsung di atas gambar PlantUML: tarik dari lifeline ke lifeline untuk membuat pesan, geser pesan naik-turun, geser peserta untuk mengubah urutan, klik dua kali untuk mengubah teks. Toolbox-nya berisi peserta, pesan, fragment (alt/opt/loop/par), dan note. Setiap edit ditulis ke teks PlantUML.
- **Multi-diagram** — tambah, ganti, dan hapus diagram dalam satu project.
- **Toolbox per kategori** — Class, Use Case, Container (Package/Folder/Frame/Rectangle/Queue/Cloud), Deployment (Node/Artifact/Component/Database/Storage), dan Note.
- **Relasi UML lengkap** — Association, Directed Association, Aggregation, Composition, Dependency, Generalization, Realization, Note Link.
- **PlantUML live sync dua arah** — edit di kanvas memperbarui teks `.puml`, dan sebaliknya. Parser sendiri, round-trip tested di `sample-puml/`.
- **plantuml.jar satu-satunya renderer** — layout, ukuran, warna, tampilan, dan export semuanya dari engine PlantUML resmi. Semua yang bisa dibuat lewat toolbox diuji lolos PlantUML asli.
- **Undo/redo, cut/copy/paste/duplicate** — satu checkpoint per aksi pengguna.
- **Element picker, styles editor, validasi dasar, panel properti.**
- **Export HD** — SVG vektor langsung dari PlantUML; PNG diraster dari SVG itu pada skala 4x (super tajam, dibatasi ~100 MP untuk diagram raksasa).
- **Agen diagram AI** — loop draft → validasi PlantUML asli → perbaiki; bisa membuat baru atau mengedit diagram aktif. Ollama lokal atau cloud.
- **MCP server** — `openplant --mcp` untuk Claude Code, Cursor, dan agen lain.
- **Shortcut gaya draw.io** — full keymap, aman saat mengetik (konteks `Canvas` vs global `OpenPlant`).
- **Tema Everblush** — layout ala StarUML: menu bar, sidebar, canvas, tool strip, navigator, drawer, status bar.

## Persyaratan

- Rust stable terbaru (`rustup update`)
- Windows, Linux, atau macOS dengan GPU yang berfungsi (ketiganya dibangun dan diuji di CI)
- Build pertama lambat (~5 menit: kompilasi GPUI + wgpu); build incremental hanya hitungan detik
- **Wajib:** Java 11+ (`plantuml.jar` diunduh dari halaman setup saat pertama dibuka). Tanpa itu diagram tidak dirender.
- Direktori `target/` debug bisa ~9 GB — `cargo clean` untuk merebut kembali ruang disk

## Instalasi & Menjalankan

```bash
cargo build
cargo test
cargo run
```

Buka file langsung:

```bash
cargo run -- diagram.puml
cargo run -- project.json
```

Build rilis:

```bash
cargo build --release
./target/release/openplant [diagram.puml | project.json]
```

Preferensi disimpan di:

```
$XDG_CONFIG_HOME/openplant/settings.json
# default: ~/.config/openplant/settings.json
```

## Penggunaan

1. Pilih tool dari tool strip (Node atau Edge).
2. Klik-drag di kanvas untuk menaruh shape; untuk edge, drag dari shape sumber ke shape target.
3. Edit label dengan `F2` / `Enter`, atau lewat panel Properties.
4. Atur gaya (fill, stroke, font, dash) lewat Styles editor.
5. `Ctrl+S` menulis balik ke file yang dibuka, `.json` maupun `.puml`. `Save As` memilih format dari ekstensi nama file. Export SVG/PNG/PlantUML ada di menu File. New, Open, dan menutup jendela bertanya dulu kalau ada perubahan yang belum disimpan.
6. Gunakan drawer PlantUML untuk melihat/mengedit teks dan sinkronisasi langsung ke kanvas.

## Format File

Dua format yang didukung:

| Format | Ekstensi | Isi |
|---|---|---|
| Project | `.json` | Project, model tree, semua diagram, dokumentasi, dan atribut elemen (`camelCase` JSON) |
| PlantUML | `.puml` | Teks PlantUML. Class/use case/component/deployment jadi shape di kanvas; diagram lain disimpan sebagai teks. Satu file satu diagram, tanpa dokumentasi elemen |

Contoh project default berisi diagram `Main` dengan `Customer —places→ Order`. Contoh PlantUML kompleks ada di `sample-puml/enterprise-library-management.puml`.

## PlantUML Two-Way Sync

- Parser subset sendiri di `src/plantuml/` memetakan teks ke shape yang bisa di-drag — grouped layout, notes, komentar `' pos`, `title`, `legend`, `preamble`.
- PlantUML sendiri yang menentukan jenis diagram (`data-diagram-type` di SVG-nya). Hanya CLASS dan DESCRIPTION yang jadi shape; selebihnya (mis. `Alice -> Bob`, yang bagi PlantUML adalah sequence) atau teks dengan baris yang tidak dikenali parser disimpan utuh sebagai teks.
- Engine PlantUML wajib: saat pertama dibuka, kalau Java atau `plantuml.jar` belum ada, muncul halaman **Set up PlantUML** yang mengunduh jar resmi ke `~/.config/openplant/plantuml.jar`. Lokasi lain bisa lewat `PLANTUML_JAR` atau `plantumlJar` di `settings.json`.
- Ikut jadi shape: `extends`/`implements`, generic (`List<T>`), nama bertitik (`com.shop.Order` jadi package bertingkat), `namespace`, dan panah berarah atau berwarna (`-left->`, `-[#red]->`), yang ditulis balik persis seperti aslinya.
- Sequence diagram yang memakai preprocessor (`!include`, `!$x`) atau komentar blok hanya bisa diedit lewat teks, dan peserta di dalam `box` tidak bisa diurutkan ulang lewat gambar.
- File `.puml` tanpa komentar `' pos` otomatis di-layout oleh PlantUML. Posisinya disalin ke kanvas (satu langkah undo). Tombol **Layout like PlantUML** di drawer melakukan hal yang sama secara manual.
- Gaya dari Styles editor (fill, garis, teks, dash, font) dan stereotype ditulis sebagai sintaks PlantUML (`#fee2e2;line:e57474`, `<<Entity>>`), jadi ikut di render, export, dan file `.puml`. Alias dan komentar dari teks asli dipertahankan.
- Error PlantUML (dengan nomor baris) tampil di bawah kanvas sambil tetap menampilkan render terakhir yang valid.
- Teks yang di-generate otomatis menambahkan `allowmixing` saat class dicampur dengan actor/usecase/component, sehingga diagram drag-and-drop tetap valid di PlantUML.
- Round-trip (`parse → layout → generate → parse`) diuji terhadap file di `sample-puml/`.

## Generator AI

Drawer AI mendukung dua provider (OpenAI-compatible chat API):

- **Lokal (default):** Ollama di `http://localhost:11434/v1`
  ```bash
  ollama serve
  ollama pull llama3.1   # atau model lain
  ```
  Daftar model diambil otomatis dari `GET /api/tags`. Pilih model, tulis prompt, Generate.
- **Cloud:** isi endpoint (default `https://api.openai.com/v1`), API key (hanya tersimpan lokal di `settings.json`), dan nama model.

Agen bekerja paling banyak 3 putaran: draft PlantUML → cek dengan PlantUML asli (syntax error + nomor baris) → kirim masalahnya kembali ke model untuk diperbaiki. Setiap langkah tampil di log tab AI. Centang **Edit current diagram** untuk mengubah diagram aktif alih-alih membuat baru.

## MCP Server

`openplant --mcp` menjalankan MCP server (JSON-RPC lewat stdio, tanpa GUI), supaya agen (Claude Code, Cursor, dll.) bisa membuat dan mengedit diagram yang langsung terlihat di OpenPlant.

| Tool | Fungsi |
|---|---|
| `plantuml_guide` | Subset PlantUML yang didukung (elemen, member class, relasi, multiplicity, note). |
| `read_diagrams` | Baca `.puml` atau semua diagram di project `.json` sebagai PlantUML (dengan baris `' pos`). |
| `write_diagram` | Validasi lalu simpan ke `.puml`, atau ke satu diagram dalam project `.json` (dibuat bila belum ada). Balasannya menyebut baris yang membuat diagram disimpan sebagai teks alih-alih shape. Ditolak bila tidak valid, kecuali `force: true`. Tanpa `' pos`, layout memakai PlantUML. |
| `validate_plantuml` | Error PlantUML asli dengan nomor baris. |
| `parse_plantuml` | JSON elemen (termasuk members) dan relasi (termasuk multiplicity). |
| `render_plantuml` | Render dengan PlantUML; mengembalikan gambar PNG agar agen bisa melihat hasilnya, atau menulis `.svg`/`.png` ke `output_path`. |
| `open_in_openplant` | Buka file di jendela OpenPlant. Jendela yang terbuka memuat ulang sendiri setiap kali file berubah (edit yang belum disimpan user tidak ditimpa). |

`validate_plantuml`, `parse_plantuml` dan `render_plantuml` menerima `text`, atau `path` (+ `diagram` untuk project).

```bash
claude mcp add openplant -- /path/to/openplant --mcp
```

Klien lain (Cursor, Claude Desktop): `{"command": "/path/to/openplant", "args": ["--mcp"]}`.

## Shortcut

Keymap gaya draw.io (`src/commands/keymap.rs`). Global memakai konteks `OpenPlant`, editing memakai konteks `Canvas` agar mengetik di field tidak mengedit diagram.

| Aksi | Shortcut |
|---|---|
| New / Open / Save / Save As | `Ctrl+N` `Ctrl+O` `Ctrl+S` `Ctrl+Shift+S` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z`, `Ctrl+Y` |
| Cut / Copy / Paste / Duplicate | `Ctrl+X` `Ctrl+C` `Ctrl+V` `Ctrl+D` |
| Delete selection / Delete all | `Del`, `Backspace` / `Ctrl+Del` |
| Select all / none / vertices / edges | `Ctrl+A` / `Ctrl+Shift+A` / `Ctrl+Shift+I` / `Ctrl+Shift+E` |
| Edit label / Cancel | `F2`, `Enter` / `Esc` |
| Command palette / Shortcut sheet | `F1` / `Ctrl+/` |
| Zoom in / out / reset / fit | `Ctrl+=` `Ctrl+-` `Ctrl+0` / `Ctrl+Shift+H`, `Ctrl+J` |
| Toggle grid / outline / format / shapes | `Ctrl+Shift+G` `Ctrl+Shift+O` `Ctrl+Shift+P` `Ctrl+Shift+K` |
| To front / to back | `Ctrl+Shift+F` / `Ctrl+Shift+B` |
| Nudge / grid-nudge | `Arrows` / `Shift+Arrows` |
| Resize / grid-resize | `Ctrl+Arrows` / `Ctrl+Shift+Arrows` |

## Struktur Proyek

Satu crate di repo root, binary `openplant`:

```
src/
  main.rs            entry point, window 1600x900
  theme.rs           palet Everblush
  model/             project/diagram/shape/relation (JSON camelCase), toolbox
  plantuml/          parse, layout, generate PlantUML subset
  workbench.rs → workbench/  state tunggal: project, selection, view,
                     panels, clipboard, undo/redo
  commands/          actions, keymap, menus, palette, shortcut sheet
  canvas/            routing, hit testing, painting shape/edge, minimap
  app/               root view: state machine Drag, dispatch run(id),
                     dialogs, sync PlantUML, inline editing
  ui/                render per region + drawer + overlays
  services/          settings, AI agent, renderer (PlantUML jar: render, sprite, export)
  mcp.rs             `openplant --mcp` server
  icons.rs → ui/icons.rs  ikon sebagai path ops (tanpa icon pack)
```

Dependensi: `gpui-kit`, `serde`, `serde_json`, `regex`, `resvg`, `ureq`. Tanpa framework UI tambahan, canvas lib, atau icon pack.

## Roadmap

- Edge ikut digambar dari PlantUML (sekarang edge masih digambar kanvas)
- Edit visual (drag-and-drop) untuk activity/state/timing; sekarang lewat teks
- Rename diagram langsung dari daftar working diagrams
- Context menu lanjutan (submenu Format, Add cloud models, Tag Editor)
- Extension system (registry + API menu/toolbox)
- Validation rules lanjutan, print & HTML export, filter explorer by kind, i18n

Detail ada di `AGENTS.md`.

## Berkontribusi

1. Fork & buat branch dari `main`.
2. Pastikan `cargo build` bebas warning dan `cargo test` hijau sebelum PR.
3. Ikuti aturan di `AGENTS.md`: Cargo only, kanvas tetap ringan, tanpa dependensi UI baru, clean-room (StarUML/draw.io hanya referensi perilaku — jangan salin kode/aset/font mereka).

## Lisensi

Copyright (C) 2026 Araryarch67 dan kontributor OpenPlant.

Program ini free software: boleh didistribusikan dan/atau dimodifikasi di bawah ketentuan **GNU Affero General Public License v3.0 atau versi setelahnya** seperti diterbitkan Free Software Foundation. Lihat file [`LICENSE`](LICENSE) untuk teks lengkap.

Konsekuensi praktis AGPL-v3: jika menjalankan versi modifikasi untuk pengguna lewat jaringan, wajib menyediakan Corresponding Source ke pengguna tersebut (pasal 13).
