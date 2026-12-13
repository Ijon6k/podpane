# ContainO v2.0 — Architecture

## Layers

```mermaid
flowchart TD
    A["main.rs<br/>application + init + window"] --> B["ContainO (app.rs)<br/>state, routes, async tasks"]
    B --> C["ui/sidebar + header"]
    B --> D["ui/pages/*"]
    D --> E["ui/components + charts"]
    B --> F["backend.rs<br/>processes + sysinfo"]
    B --> G["settings.rs<br/>Appearance JSON"]
    B --> H["theme.rs<br/>Theme + backdrop"]
    F --> I["wsl.exe -d <distro> -- <engine>"]
    F --> J["podman / docker"]
    F --> K["sysinfo System/Disks"]
```

Aturan:

1. **Engine = proses.** Tidak ada socket atau SDK. `wsl.exe` menjadi jembatan
   ke distro; host native menjalankan binary langsung.
2. **I/O di background.** Semua aksi/logs/stats berjalan di
   `cx.background_executor()`; hasil ditulis lewat `WeakEntity::update`.
3. **State milik `ContainO`.** Tidak ada global mutable. `Appearance` adalah
   satu-satunya state yang dipersist ke disk.

## State

```text
ContainO
├─ route / view_mode / filter / expanded
├─ containers: Vec<Container>          (ps -a)
├─ console: Option<Console>            (logs / exec)
├─ metrics / storage / prune_items     (sampler)
├─ images_total / images_unused / volumes_total
├─ workspaces + active_workspace + engine
├─ appearance: Appearance
├─ deploy form entities (InputState) + env_rows
├─ status + _tasks: Vec<Task<()>>
```

`Container` fields (semua `SharedString` agar murah di-clone):
`id, name, image, status, port, cpu, memory, uptime, mem_detail, net_io, block_io`.

`PruneItem { kind: PruneKind, detail, size, size_bytes }` — identitas tetap 8
kategori, isi diperbarui dari `system df`.

## Live sampling

```mermaid
sequenceDiagram
    participant UI as ContainO
    participant Sampler
    participant Host as sysinfo
    participant Engine as podman/docker
    UI->>Sampler: spawn loop
    loop setiap 3 dtk
        Sampler->>UI: current_target()
        alt target tersedia
            Sampler->>Host: refresh CPU/RAM (disks bila storage tick)
            Sampler->>Engine: stats --no-stream (tiap 6 dtk)
            Sampler->>Engine: system df + counts (tiap 30 dtk)
            Sampler-->>UI: Sample { host, engine, storage }
            UI->>UI: apply_sample + notify
        else belum ada engine
            Sampler->>Sampler: tunggu 2 dtk, ulangi
        end
    end
```

Pemetaan ke kartu:

| Kartu | Data |
|---|---|
| CPU | `global_cpu_usage`, cores, histori 48 sampel |
| Memory | host used (sysinfo) − engine used (Σ stats) vs engine used |
| Storage | disk total/free (sysinfo) + images/volumes/containers/cache (`system df`) |
| Workloads | jumlah container running/total dari `ps` |

Prune sizes diambil dari `RawReclaimable` (Podman) atau `Reclaimable` (Docker);
ukuran teks diparse dengan unit desimal/biner.

## Appearance & backdrop

```text
Appearance { backdrop, preset, window_opacity, sidebar_opacity, blur }
              │
              ├─ window.set_background_appearance(Opaque|Blurred|Mica|MicaAlt)
              └─ Theme::update(background/sidebar alpha, accent)
```

- `Opaque` memaksa alpha 1.
- Selain itu: `canvas_alpha = opacity/100 * (1 - 0.45*blur/100)`,
  `sidebar_alpha` memakai formula serupa (clamp agar teks tetap terbaca).
- Windows hanya menyediakan material backdrop, bukan radius blur; slider blur
  mengatur transparansi tint (di UI dijelaskan eksplisit).
- Pengaturan disimpan JSON di `%APPDATA%\ContainO\appearance.json` atau
  `~/.config/containo/appearance.json`.

## Engine command builder

```text
workspace.distro = Some(d)
  -> wsl.exe -d d -- <engine> <args>
workspace.distro = None
  -> <engine> <args>
```

Args deploy dibangun sebagai `Vec<String>` (`run -d --name ... image`), lalu
dipakai untuk tiga hal: preview, clipboard, dan eksekusi nyata. Dengan begitu
preview tidak bisa “berbohong” terhadap apa yang dijalankan.

## Logs & terminal

- Logs: `logs --tail 300 <name>`, hasil disimpan di `Console.output` (cap 200 kB).
- Terminal: `exec <name> sh -lc "<cmd>"`, output ditambahkan ke buffer yang sama.
- Setiap task membandingkan `Console.container` agar hasil lama tidak menimpa
  drawer baru.

## Efisiensi

- Satu `System`/`Disks` per sampler; refresh CPU hanya 3 dtk sekali.
- Refresh disk hanya saat storage tick (30 dtk).
- Histori `Vec` di-cap 48; console di-drain ke 200 kB.
- Tidak ada parsing JSON images penuh; prune memakai agregat `system df`.
- Daftar image memakai `--format` template ringan (nama/tag/size/created) dengan
  fallback JSON; hanya dimuat saat halaman Images dibuka atau di-refresh.
- `OnceLock` menyimpan hasil enumerasi font.

## Validasi

- `cargo check` — clean.
- `cargo test --bin containo` — 5 test: `parse_size`, ps Podman, JSON-lines
  Docker, `system df` Podman/Docker, template images.
- Smoke test: binary hidup >12 dtk tanpa panic.
