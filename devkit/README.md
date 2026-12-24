# ExiLense · Development kit v0.1

Paket ini berisi rencana implementasi dan data uji. Seluruh tiket berstatus `todo`, seluruh skenario penerimaan berstatus `not_run`. Implementasi aplikasi belum termasuk.

## Mulai dari sini

1. Baca bagian 02-06 di [spesifikasi](docs/requirements.md). Pastikan platform bermain, mode layar, bahasa klien dan patch pada EX-03 sebelum membangun overlay.
2. Kerjakan EX-01, EX-02 dan EX-03. Catat hasil pada [lembar validasi](planning/validation.md). Jika belum ada sampel nyata, kerjakan domain memakai data sintetis tanpa mengklaim dukungan patch.
3. Bangun prototipe yang menerima teks tempel. Uji kalkulator sebelum menambahkan integrasi native. Gunakan EX-04 sampai EX-09 sebagai batas prototipe.
4. Lanjutkan ke integrasi dan audit EX-10 sampai EX-14. Nonaktifkan fitur opsional jika belum bisa memenuhi batas akses.
5. Gunakan EX-15 sampai EX-18 dan bagian 21 spesifikasi untuk memutuskan apakah build pribadi layak digunakan.

## Isi

| Berkas | Fungsi |
| --- | --- |
| [docs/requirements.md](docs/requirements.md) | Spesifikasi utama dengan ID bagian yang sama seperti nomor halaman PDF. |
| [planning/backlog.json](planning/backlog.json) | 18 tiket, estimasi jam, dependensi, syarat selesai, ID requirement dan relasi ke QA. |
| [planning/validation.md](planning/validation.md) | Template kajian akses, bukti platform, anotasi dan keputusan rilis. |
| [tests/acceptance.json](tests/acceptance.json) | 26 skenario pengujian beserta ekspektasi dan ID tiket terkait. |
| [tests/risk-vectors.json](tests/risk-vectors.json) | 18 contoh evaluasi dan 5 contoh batas klasifikasi, seluruhnya sintetis. |
| [tests/README.md](tests/README.md) | Kontrak nilai uji dan petunjuk memakai contoh. |

## Konvensi

- ID G mengatur batas akses, F mengatur fitur, N mengatur kualitas, W adalah modifier dan B adalah bonus kombinasi.
- Tahap S0 sampai S3 bersifat berurutan. Sebuah tiket dapat dimulai setelah dependensi eksplisitnya terpenuhi serta keputusan tahap sebelumnya tersedia. Hubungan QA menunjukkan cakupan. Kasus integrasi dapat ditunda hingga perangkat tersedia dan harus dicatat.
- Saat spesifikasi berubah, perbarui versi, daftar tiket, aturan dan kasus uji yang terdampak dalam perubahan yang sama.
- Simpan data asli di lokasi lokal privat. Jangan kirim clipboard, tangkapan layar atau informasi akun ke repositori.

ExiLense adalah proyek independen yang tidak berafiliasi dengan atau didukung oleh Grinding Gear Games. Periksa kembali [aturan GGG](https://www.pathofexile.com/developer/docs) dan [Terms of Use](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) sebelum rilis.

