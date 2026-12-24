# Kontrak pengujian

## Uji domain

`risk-vectors.json` menguji input yang sudah dinormalisasi. Data sintetis ini tidak mewakili hasil uji aplikasi, salinan klien, atau jaminan bahwa suatu kombinasi bisa muncul pada satu tier.

- `input.profile` adalah proyeksi untuk evaluator. Field UI dan DB seperti waktu terakhir diubah tidak diperlukan. Angka total dan cap dinyatakan dalam poin persen.
- `input.mods` berisi satu ID dan nilai positif per entri. Misalnya angka 8 untuk W1 berarti pengurangan sebesar 8 poin. Pertahankan duplikat hingga pemeriksaan kelengkapan selesai.
- `input.issues` merupakan hasil validasi sebelumnya. Jika tidak kosong, harapkan REVIEW dengan skor null. Peringatan yang sudah diketahui tetap harus terlihat. Tanpa mod, evaluator juga harus menolak hasil lengkap.
- `0.1-demo` adalah versi aturan simulasi yang sesuai dengan bagian 07-09. Jangan mengaktifkannya sebagai paket klien tervalidasi.
- `expected` berisi subset hasil wajib. Bandingkan skor dan label secara eksak. Bila tersedia, cocokkan semua pasangan ID dan poin di `contributions` secara eksak, termasuk nilai nol. Urutan properti objek tidak penting.
- `expected.fire` adalah proyeksi hasil simulasi Fire saja. `before` dan `after` menggunakan hit 1.000. `deltaPct` dihitung sebelum pembulatan. Lakukan pengujian tambahan untuk Cold dan Lightning.
- `classification` memeriksa fungsi klasifikasi terpisah saat tidak ada preferensi atau isu. Nilai raw 120 menjadi skor 100. Kasus batas dapat diuji terpisah dari kombinasi mod yang benar-benar bisa muncul.

## Pemetaan ke Jest

Gunakan pengujian berbasis tabel untuk setiap elemen `cases`, lalu uji `classification` secara terpisah. Tampilkan ID contoh pada nama kasus. Implementasikan perhitungan di kode produksi secara independen dari hasil yang diharapkan. Tambahkan regresi untuk profil tak lengkap, angka tidak sah, perubahan urutan, aturan lama dan input yang terpotong.

## Uji penerimaan

`acceptance.json` memuat skenario produk. Grup A menguji akses, input dan profil. Grup B menguji parser dan keputusan. Grup C menguji desktop dan rilis. Gunakan status `not_run`, `pass`, `fail`, `blocked` atau `not_applicable`. Catat alasan serta bukti aktual per kasus. Pertahankan data dasar dan simpan salinan hasil per build.

