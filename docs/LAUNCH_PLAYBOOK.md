# 🚀 Panduan Launch Viral GitHub (`HEALTH-SSDAI` / `ssdai`)

Dokumen ini adalah *checklist* langkah-demi-langkah supaya repositori **`HEALTH-SSDAI`** langsung menarik perhatian (*GitHub Trending / FYP*, `r/LocalLLaMA`, `r/rust`, `Show HN`, dan X) begitu kamu publish sendiri ke GitHub.

---

## Tahap 1 — Persiapan 2 Menit Sebelum Push (Wajib!)

1. **Ganti placeholder `OWNER` menjadi username GitHub-mu** di 5 file ini (cukup jalankan 1 perintah PowerShell ini di dalam folder `D:\Project-Learn\APP\HEALTH-SSDAI` — ganti `USERNAME_KAMU`):
   ```powershell
   $user = "USERNAME_KAMU"
   @("Cargo.toml", "README.md", "install.ps1", "install.sh", "src\tui\receipt.rs") | ForEach-Object {
       (Get-Content $_ -Raw) -replace "qiuuuz/HEALTH-SSDAI", "$user/HEALTH-SSDAI" | Set-Content $_ -NoNewline
   }
   ```
2. **Buat repo baru di GitHub** bernama `HEALTH-SSDAI` (Public, **jangan** centang *Add a README* / *.gitignore* / *License*).
3. **Commit & Push + Trigger Automated Release Binary (`v0.1.0`):**
   ```powershell
   cd D:\Project-Learn\APP\HEALTH-SSDAI
   git init -b main
   git add .
   git commit -m "feat: initial release of HEALTH-SSDAI (ssdai) v0.1.0"
   git remote add origin https://github.com/qiuuuz/HEALTH-SSDAI.git
   git push -u origin main

   # Penting! Tag v0.1.0 otomatis memicu GitHub Actions untuk mem-build .exe, macOS, & Linux binary!
   git tag v0.1.0
   git push origin v0.1.0
   ```
4. **Tunggu ~4 menit** sampai tab **Actions** berwarna hijau dan tab **Releases** sudah berisi file `ssdai-x86_64-pc-windows-msvc.zip`, macOS `.tar.gz`, Linux `.tar.gz`, dan `SHA256SUMS.txt`. *(Jangan posting ke Reddit/HN sebelum tab Releases terisi supaya 1-line installer langsung jalan!)*

---

## Tahap 2 — Optimasi Halaman Repo GitHub (Supaya Conversion Rate ke Star Tinggi)

1. **Klik ikon gerigi di bagian "About" (kanan atas repo GitHub):**
   - **Description (persis 140 karakter):**
     > `SSD circuit breaker & TrueColor TUI for local LLMs and AI agents. Tracks process-tree writes + swap thrashing, enforces TBW budgets & freezes runaways.`
   - **Topics (masukkan 10 tag pencarian terbesar):**
     `rust`, `tui`, `ratatui`, `llm`, `ollama`, `ai-agents`, `ssd`, `nvme`, `system-monitor`, `cli`
2. **Upload Social Preview Card (biar link GitHub keren saat di-share di X / Discord / WA):**
   - Buka [assets/social-preview.svg](../assets/social-preview.svg) di browser, screenshot/export ke PNG `1280x640`, lalu upload di **Repo Settings → General → Social preview**.

---

## Tahap 3 — Draf Postingan Viral Siap Copy-Paste

> **Jam Terbaik Posting (WIB):** Selasa–Kamis pukul **19.30 – 22.00 WIB** (jam makan siang AS & sore Eropa).

### 1. Reddit `r/LocalLLaMA` *(Paling Cepat Ramai — Komunitas Paling Peduli SSD & Swap!)*
- **Title:**
  `I built a tiny (<10MB RAM) Rust SSD circuit breaker + TrueColor TUI that catches runaway AI agents & LLM swap thrashing before they burn your NVMe`
- **Body:**
  > After seeing multiple reports of autonomous coding agents and oversized local LLMs silently burning hundreds of GB of SSD TBW overnight (especially via RAM→Swap thrashing and short-lived child process loops), I built **`ssdai` (HEALTH-SSDAI)** in pure Rust.
  >
  > **What it does differently from `btop` / Task Manager:**
  > - **Process-tree write budgets + exited-child latching:** Short-lived worker processes spawned by agents don't vanish from the byte counter.
  > - **Non-destructive Auto-Freeze (`NtSuspendProcess` / `SIGSTOP`):** Freezes runaway AI trees at `0 MB/s` when they breach your budget so you don't lose unsaved work.
  > - **Zero-Admin NVMe SMART card (`ssdai check`):** Reads NVMe wear %, temp, and TBW without root/Admin and gives an `A+..F` AI Endurance Grade.
  > - **Safe zero-write demo (`ssdai top --demo`):** Try the 24-bit TrueColor TUI without writing a single byte to your SSD.
  >
  > Repo (MIT/Apache-2.0, prebuilt Win/macOS/Linux binaries): `https://github.com/qiuuuz/HEALTH-SSDAI`
  >
  > **Drop your `ssdai check` grade & NVMe TBW in the comments—curious how much wear local LLMs have put on your drives!**

### 2. Reddit `r/rust` & `r/commandline`
- **Title:**
  `ssdai: A <10MB RAM, zero-kernel-driver Rust TUI (ratatui) that acts as an SSD circuit breaker for runaway AI agents`
- **Angle:** Ceritakan temuan teknis paling menarik: kompilasi *pure-Rust* tanpa `cc` di `windows-gnu`, pembacaan zero-admin NVMe Log Page `0x02` via `\\.\C:` `IOCTL_STORAGE_QUERY_PROPERTY`, validasi Windows IPC pipe vs `IOCTL_DISK_PERFORMANCE`, dan *write-ahead* `frozen_ledger.json` dengan pengecekan `(pid, start_time)`.

### 3. Hacker News (`Show HN`)
- **Title:**
  `Show HN: Ssdai – Cross-platform Rust SSD circuit breaker for runaway AI agents`
- **First Comment:** Jelaskan masalah dua jalur pengikisan SSD (*exited-child writes* + *monotonic swap-out churn*), kenapa *freeze-first* lebih aman daripada *kill*, dan sebutkan `ssdai top --demo` untuk uji coba instan.

### 4. X / Twitter Thread
- **Tweet 1 (Lampirkan screenshot `ssdai top --demo` + `ssdai check`):**
  > Local AI agents & LLM swap thrashing can silently eat hundreds of GB of your NVMe SSD lifespan overnight.
  >
  > So I built **HEALTH-SSDAI (`ssdai`)** — an open-source, `<10 MB` RAM Rust circuit breaker & TrueColor TUI for Windows, macOS & Linux.
  >
  > Try safely in 5s (`0 bytes` written): `ssdai top --demo`
  >
  > 🧵👇 `https://github.com/qiuuuz/HEALTH-SSDAI`
