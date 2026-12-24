# ExiLense | Spesifikasi produk dan rencana pengembangan

Draf v0.1 · 24 Desember 2026 · Path of Exile 2 · Rilis pribadi

**Tujuan.** Membantu pemain memilih Waystone dengan melihat dampak modifier pada pertahanan karakter sebelum membuka map.

**Ringkasan.** 18 tiket, 26 skenario penerimaan, estimasi dasar 114 jam. Dukungan patch dan perangkat masih perlu diuji.

> **Contoh sintetis, Duelist Bleed.** W2 (+30), W3 (+20) dan B2 (+10) menghasilkan HIGH, 60/100. Pertimbangkan Waystone lain.

## Daftar isi

- [02 · Cakupan rilis pribadi](#bagian-02)
- [03 · Batas interaksi dengan game](#bagian-03)
- [04 · Dari profil ke keputusan](#bagian-04)
- [05 · Profil dan pertahanan dasar](#bagian-05)
- [06 · Input dan parser Waystone](#bagian-06)
- [07 · Delapan keluarga modifier](#bagian-07)
- [08 · Simulasi hit elemental](#bagian-08)
- [09 · Keputusan dan alasan](#bagian-09)
- [10 · Panel yang tidak mengganggu](#bagian-10)
- [11 · Pisahkan domain dari desktop](#bagian-11)
- [12 · Kontrak data dan penyimpanan](#bagian-12)
- [13 · Syarat kualitas yang terukur](#bagian-13)
- [14 · Dari prototipe ke rilis pribadi](#bagian-14)
- [15 · Validasi dan fondasi](#bagian-15)
- [16 · Kalkulasi dan desktop](#bagian-16)
- [17 · Ketahanan dan penerimaan](#bagian-17)
- [18 · Izin, input dan profil](#bagian-18)
- [19 · Parser dan penilaian](#bagian-19)
- [20 · Desktop dan rilis](#bagian-20)
- [21 · Keputusan rilis dan pemulihan](#bagian-21)
- [22 · Prioritas berikutnya](#bagian-22)
- [23 · Modul yang perlu validasi](#bagian-23)
- [24 · Sumber dan batas kepastian](#bagian-24)

<a id="bagian-02"></a>

## 02 · Cakupan rilis pribadi

ExiLense membantu pemain PoE 2 memutuskan apakah suatu Waystone layak dijalankan dengan pertahanan karakter saat ini. Hasil harus dapat dijelaskan dalam sekali lihat.

### Pertanyaan yang dijawab

| Saat bermain | Jawaban yang dibutuhkan | Fitur |
| --- | --- | --- |
| Sebelum membuka map | Mod mana yang berisiko untuk profil ini? Apa dampaknya jika dimainkan? | Waystone Risk Analyzer |
| Setelah mengganti gear | Resistansi apa yang masih kurang? Berapa selisihnya dari batas saat ini? | Defence Analyzer |
| Saat ada istilah asing | Bagian mana yang belum dikenali dan perlu saya periksa sendiri? | Rincian hasil dan status REVIEW |

### Batas MVP v0.1

Target awal ialah satu pemain PC dengan beberapa profil lokal. Antarmuka berbahasa Indonesia, teks item berbahasa Inggris. Profil Duelist Bleed hanya contoh untuk pengujian. Pengguna memasukkan statistik karakternya sendiri.

Dukung salinan teks Waystone Magic atau Rare yang teridentifikasi. Batasi evaluasi pada delapan keluarga modifier. Tidak ada koneksi akun, pemantauan combat, OCR, AI, pembacaan log, harga pasar, prediksi DPS atau perubahan pada game.

> **Keputusan desain**
>
> Tampilkan risiko tambahan dari modifier yang terdeteksi. Pisahkan celah pertahanan dasar dari skor map. Label LOW tetap bisa muncul bersama peringatan resistansi dasar yang lemah.

### Panduan membaca

| Bagian | Isi |
| --- | --- |
| 03 - 05 | Kebijakan, perjalanan pengguna, profil dan pertahanan. |
| 06 - 10 | Parser, aturan, simulasi, keputusan dan perilaku panel. |
| 11 - 14 | Arsitektur, data, kualitas dan jadwal kerja. |
| 15 - 20 | Tiket implementasi beserta skenario pengujian. |
| 21 - 24 | Keputusan rilis, fungsi lanjutan dan daftar sumber. |

<a id="bagian-03"></a>

## 03 · Batas interaksi dengan game

Setiap integrasi harus bisa diuji tanpa menjalankan aksi apa pun di dalam PoE 2. Berlakukan batas ini juga pada build eksperimen dan jalur penanganan kesalahan.

### Kebijakan resmi yang memengaruhi desain

GGG mengizinkan aplikasi yang berjalan independen dengan syarat tertentu. Pengguna harus mengetahui bagaimana aplikasi memanfaatkan data layar, clipboard atau log. Pembacaan layar atau clipboard dibatasi satu kali per penekanan tombol manual. Ketentuan macro juga membatasi pemicu, fungsi dan jumlah aksi. [S1]

Pasal 7 membatasi perubahan klien atau data, bot, ekstraksi situs dan rekayasa balik. Dokumentasi developer membatasi akses ke resource yang didukung. Persetujuan resmi untuk ExiLense belum ada. [S1, S2]

### Kontrol yang ditetapkan untuk ExiLense

| ID | Kontrol | Kriteria implementasi |
| --- | --- | --- |
| G01 | Persetujuan | Jelaskan data, tujuan dan penyimpanan. Hotkey mati saat aplikasi dibuka dan harus diaktifkan per sesi. Izin dapat dicabut kapan saja. |
| G02 | Satu tindakan | Baca clipboard maksimal sekali untuk setiap penekanan yang diterima. Tidak ada polling, listener perubahan, retry, pembacaan layar atau timer pengambil data. |
| G03 | Tidak mengendalikan game | Tidak mengirim tombol, klik, chat atau perintah. Tidak membaca memori, jaringan, log atau file game. Tidak melakukan injection, hook ke proses game atau simulasi Ctrl+C. |
| G04 | Isolasi data | MVP bekerja offline. Tanpa scraping, API privat, cookie sesi, token, telemetry, webview jarak jauh atau unduhan paket otomatis. |
| G05 | Identitas dan tinjauan | Gunakan identitas sendiri. Pasang pernyataan independensi pada Tentang dan README. Tinjau ulang aturan GGG sebelum setiap rilis. [S1] |

> **Jika aturan berubah**
>
> Nonaktifkan fitur terdampak sampai selesai ditinjau. Simpan bukti dan tanggal pemeriksaan. Penggunaan desain ini tidak menjamin akun bebas dari tindakan GGG.

<a id="bagian-04"></a>

## 04 · Dari profil ke keputusan

Sebagai pemain yang sedang mapping, saya ingin melihat apa yang berubah pada pertahanan saya tanpa membuka kalkulator atau memberi aplikasi akses terus-menerus.

### Alur pertama kali

| Tahap | Tindakan pemain | Perilaku aplikasi |
| --- | --- | --- |
| 01 | Baca batas penggunaan. | Jelaskan bahwa data diproses lokal, analisis hanya mencakup mod tertentu dan input tidak dipantau. Tawarkan jalur tempel. |
| 02 | Buat profil dan pilih patch. | Validasi statistik dan ketergantungan build. Tunjukkan nilai efektif dan selisih terhadap cap sebelum menyimpan. |
| 03 | Pilih cara analisis. | Mode tempel siap dipakai. Mode hotkey meminta persetujuan terpisah, menguji konflik dan memperingatkan bahwa shortcut juga aktif saat aplikasi lain berada di depan. |
| 04 | Coba contoh sintetis. | Tampilkan penanda Demo. Contoh tidak membaca clipboard, tidak disimpan sebagai profil aktif dan tidak dihitung dalam pilot. |

### Saat memilih Waystone

Pemain mengarahkan kursor dan menyalin item sendiri dengan Ctrl+C. Di mode tempel, pemain menekan Ctrl+V di kolom ExiLense, lalu memilih Analisis. Di mode hotkey, pemain menekan shortcut terpisah setelah menyalin. Aplikasi tidak pernah menekan tombol salin.

Sebelum hasil ditampilkan, ambil snapshot profil dan versi aturan, klasifikasikan input, lalu terapkan aturan. Tampilkan nama item, tier dan profil agar pemain dapat mendeteksi salinan lama. Pemain sendiri memilih menjalankan, menyimpan atau mengganti Waystone.

> **Batas yang perlu terlihat di UI**
>
> Clipboard dapat berisi item lama jika penyalinan gagal. Aplikasi tidak bisa membuktikan item masih berada di bawah kursor. Minta pemain mencocokkan judul, tier dan modifier sebelum mengambil keputusan.

### Setelah karakter berubah

Pemain memperbarui statistik di profil setelah berganti gear atau passive. Setiap perubahan membatalkan hasil yang tampil. Analisis berikutnya memerlukan input manual baru.

<a id="bagian-05"></a>

## 05 · Profil dan pertahanan dasar

Profil bersifat manual. Simpan statistik pada kondisi yang konsisten, misalnya di hideout tanpa buff sementara. Tampilkan nama profil dan waktu perubahan terakhir.

### F01   Kelola profil

Buat, ubah, aktifkan dan hapus profil dengan konfirmasi. Nama 1-48 karakter setelah trim dan unik tanpa membedakan kapital. Maksimal satu profil aktif. Menghapus profil aktif mengembalikan aplikasi ke pemilih profil. Revisi bertambah setiap kali data berubah.

| Bidang | Validasi produk | Kegunaan |
| --- | --- | --- |
| Life, ES, Armour | Life positif. ES dan Armour opsional, bilangan bulat 0 sampai 10 juta. | Ringkasan saja. Nilai kosong berbeda dari nol. Life bilangan bulat hingga 10 juta. |
| Fire, Cold, Lightning, Chaos | Total tanpa cap setelah penalti, dari -200 sampai 500. Cap saat ini 1-90. Semua wajib dalam poin persen bulat. | Cap berarti batas maksimum. Simpan total dan cap terpisah. Rentang ini batas input produk. Jangan isi nilai yang hilang dengan 75. |
| Ketergantungan build | Tiga jawaban ya/tidak wajib. Armour, cooldown dan damage elemental. | Dipilih pemain. Nama class atau angka Armour saja tidak menyimpulkan relevansi. |
| Preferensi dan versi | Daftar ID mod yang dihindari, patch aktif dan konfirmasi profil standar. | Versi dikonfirmasi manual. Build dengan imunitas atau konversi di luar model diarahkan ke REVIEW. |

### F02   Tunjukkan selisih pertahanan

Hitung efektif = min(total, cap), kekurangan = max(0, cap - total) dan cadangan = max(0, total - cap). Tampilkan empat baris, urutkan kekurangan terbesar lebih dulu. Gunakan urutan Fire, Cold, Lightning, Chaos untuk nilai yang sama. Cadangan tidak menaikkan maksimum. [S6]

> **Contoh profil**
>
> Fire 95/75 berarti efektif 75 dengan cadangan 20 poin. Cold 62/75 kurang 13 poin. Chaos -10/75 kurang 85 poin. Angka ini menunjukkan selisih ke cap profil, tanpa menetapkan target wajib untuk semua build.

<a id="bagian-06"></a>

## 06 · Input dan parser Waystone

Parser harus mempertanggungjawabkan setiap baris. Hasil yang tidak lengkap harus terlihat jelas, termasuk saat sebagian modifier berhasil dikenali.

### F03   Dua jalur input

Mode tempel memakai satu Ctrl+V yang disengaja di kolom aplikasi, tanpa pemanggilan API clipboard tambahan. Analisis memakai buffer itu. Mode hotkey opsional hanya membaca teks sekali pada transisi tombol dilepas ke ditekan. Abaikan repeat dan input saat sibuk, tanpa antrean. Jika izin ditolak atau pembacaan gagal, minta pengguna mencoba lagi secara manual.

### F04 - F06   Urutan pemrosesan

| ID | Tahap | Perilaku yang dapat diuji |
| --- | --- | --- |
| F04 | Validasi awal | Maksimal 16 KiB UTF-8 sebelum normalisasi. Tolak teks kosong, NUL, dua item, kelas lain, rarity atau bahasa di luar cakupan. Jangan tampilkan ulang teks yang gagal klasifikasi. Tier harus termasuk daftar yang teruji pada paket aktif. |
| F04 | Normalisasi | Samakan CRLF dan LF, trim ujung baris, rapikan whitespace dan tanda minus. Pertahankan angka, tanda, persen, pemisah blok dan nomor baris sumber. |
| F05 | Struktur | Kenali header, tier, properti dan blok mod dari contoh EN yang ditinjau. Metadata hanya boleh dilewati lewat daftar pola eksplisit berversi. Jangan mengandalkan posisi tetap. |
| F05 | Pencocokan | Cocokkan seluruh baris dengan tepat satu pola. Normalisasi ke ID dan besaran. Simpan nomor baris untuk detail. Tandai angka di luar domain pola untuk REVIEW. Tidak ada fuzzy matching. |
| F06 | Kelengkapan | Waystone dikenali tetapi ada mod asing, duplikat, ambigu, tanpa mod, belum diidentifikasi, potongan terdeteksi atau patch berbeda menghasilkan REVIEW. Hitung semua baris, termasuk yang tak cocok. |

> **Batas format**
>
> Buang buffer mentah segera setelah parsing, pembatalan atau kegagalan. Gunakan salinan biasa dari klien yang diuji. Format advanced, locale lain, teks tooltip hasil OCR dan format yang belum pernah diverifikasi berada di luar MVP. Salinan terpotong yang masih valid secara sintaksis bisa luput.

<a id="bagian-07"></a>

## 07 · Delapan keluarga modifier

Gunakan ID stabil untuk memisahkan teks klien, kalkulasi dan penjelasan. Ini daftar awal untuk diverifikasi terhadap sampel nyata pada patch yang dipilih. [S4, S5]

| ID | Makna input | Kontribusi terhadap skor |
| --- | --- | --- |
| W1 | Penurunan maximum player resistances | 30 jika kenaikan kerusakan relatif terbesar pada hit elemental mencapai 25% atau lebih. 15 jika positif di bawah 25%. Selain itu 0. |
| W2 | Damage tambahan sebagai Chaos | 30 jika Chaos efektif profil awal di bawah 30%. Jika 30% atau lebih, beri 15. |
| W3 | Less recovery rate Life dan ES | 20 jika penalti minimal 30%. Selain itu 15. Jangan samakan dengan cooldown recovery. |
| W4 | Peningkatan attack, cast dan movement speed monster | 15 jika nilainya minimal 12%. Selain itu 10. Ketiga aspek harus cocok dengan pola yang sama. |
| W5 | Peningkatan monster damage | 20 jika nilainya minimal 20%. Selain itu 10. Jalur ini tidak mengukur besarnya hit musuh. |
| W6 | Monster memecah Armour | 20 jika pengguna mengandalkan Armour. Jika tidak, beri 5. |
| W7 | Less cooldown recovery rate | 15 jika build bergantung pada cooldown. Jika tidak, beri 0. |
| W8 | Penambahan resistansi elemental monster | 15 jika damage elemental penting bagi build. Jika tidak, beri 0. Ini penalti kecepatan clear. |

### Bonus kombinasi

B1 menambah 10 jika W1 menyumbang poin positif dan W5 hadir. B2 menambah 10 jika W2 dan W3 hadir. Hitung masing-masing sekali. Tampilkan bonus sebagai baris tersendiri di rincian.

> **Asumsi yang harus dikalibrasi**
>
> Bobot dan ambang ini usulan ExiLense. Sebagian aturan hanya mempertimbangkan keberadaan modifier. Validasi teks, tanda dan rentang per patch menggunakan salinan pemain. Tahan aturan yang belum terbukti.

<a id="bagian-08"></a>

## 08 · Simulasi hit elemental

F07 menghitung skenario terkontrol untuk satu elemen dan satu hit dasar sebesar 1.000. Tampilkan dampak relatif agar pemain tidak menyamakan kehilangan poin resistansi dengan persentase damage tambahan.

### Algoritme W1

Gunakan r sebagai total resistansi setelah penalti, c sebagai batas saat ini dan m sebagai besaran positif pengurangan maksimum. Contoh input -8% dipetakan menjadi m = 8. Jalankan per Fire, Cold dan Lightning. [S6]

| Besaran | Rumus |
| --- | --- |
| Resistansi awal dan akhir | R0 = min(r, c)     /     R1 = min(r, c - m) |
| Damage sebelum dan sesudah | D0 = 1.000 × (1 - R0 / 100)     /     D1 = 1.000 × (1 - R1 / 100) |
| Perubahan relatif | Delta = 100 × (D1 - D0) / D0 |
| Kontribusi W1 | Gunakan Delta terbesar sebelum pembulatan. Bandingkan rasio eksak atau kalikan silang untuk menghindari galat ambang. |

### Satu Waystone, tiga kondisi awal

| Total / cap | Cap baru | Efektif baru | D0 ke D1 | Perubahan |
| --- | --- | --- | --- | --- |
| 75 / 75 | 67 | 67 | 250 ke 330 | +32% |
| 70 / 75 | 67 | 67 | 300 ke 330 | +10% |
| 60 / 75 | 67 | 60 | 400 ke 400 | 0% |

Jika r sudah di bawah cap yang baru, modifier W1 tidak menambah damage pada elemen tersebut. Pertahanan awal yang lemah tetap ditandai di F02. Tampilkan maksimal satu desimal untuk persen dan hit, gunakan koma di UI dan angka numerik di JSON.

> **Batas interpretasi**
>
> Hit ini hanya memperhitungkan resistansi. Jangan gabungkan W2-W8 ke angka hit. Abaikan interaksi lain seperti penetration, konversi, block, debuff, imunitas dan efek area lain. Chaos ditampilkan terpisah di profil. Tidak ada estimasi peluang mati atau EHP total.

<a id="bagian-09"></a>

## 09 · Keputusan dan alasan

F08 menghasilkan skor heuristik 0-100 hanya jika evaluasi lengkap. F09 menampilkan bukti dan urutan pemeriksaan. Prioritas dibaca dari atas ke bawah.

| Hasil | Kondisi pertama yang cocok | Respons untuk pemain |
| --- | --- | --- |
| ERROR | Input ditolak, profil tidak tersedia atau pembacaan gagal. | Hapus hasil lama. Jelaskan langkah perbaikan. Skor kosong. |
| REVIEW | Ada masalah kelengkapan F06, profil di luar model atau paket belum sah. | Periksa manual. Tunjukkan peringatan yang diketahui, termasuk preferensi. Skor kosong. |
| AVOID | Data lengkap dan satu ID cocok dengan daftar hindari. | Tandai preferensi yang cocok meskipun skornya rendah. Skor tetap terlihat. |
| HIGH | Skor 55-100. | Risiko tambahan tinggi. Pertimbangkan Waystone lain. |
| CAUTION | Skor 25-54. | Periksa kombinasi berbahaya dan titik lemah profil. |
| LOW | Skor 0-24. | Dampak tambahan rendah untuk mod yang dinilai. Tetap tampilkan celah pertahanan. |

### Cara menghitung dan menjelaskan

Jumlahkan kontribusi tiap ID unik serta B1 dan B2, lalu batasi ke 100. Simpan jumlah mentah di detail. Urutkan masalah kelengkapan, preferensi, lalu kontribusi dari terbesar ke terkecil. Untuk nilai sama, urutkan menurut ID secara leksikografis. Tampilkan dua alasan pertama dan jumlah sisanya.

> **Contoh pengujian V03 dan V04**
>
> Dengan W2 sebesar 20% dan W3 sebesar 36%, profil Chaos 10% mendapat 30 + 20 + 10 = 60 (HIGH). Ketika Chaos menjadi 55%, hasilnya 15 + 20 + 10 = 45 (CAUTION). Hanya satu atribut profil yang berubah.

Coverage ditulis sebagai jumlah mod teridentifikasi unik dibagi semua baris kandidat mod, termasuk yang tidak cocok. Header, baris kosong, pemisah dan metadata sah dikeluarkan dari penyebut. Jika penyebut nol, tampilkan keterangan bahwa tidak ada mod yang dapat dinilai.

Jangan tampilkan skor sebagai persentase kemungkinan mati. Versi aturan, nilai masukan, alasan dan waktu analisis harus dapat ditelusuri dari panel detail.

<a id="bagian-10"></a>

## 10 · Panel yang tidak mengganggu

Pemain tetap memegang kendali atas game. Panel hanya menampilkan hasil. Seluruh pengaturan dan penjelasan panjang berada di jendela utama.

### F10   Hierarki informasi

| Permukaan | Isi | Interaksi |
| --- | --- | --- |
| Profil | Nama aktif, revisi, waktu edit, statistik, flag dan preferensi. | Buat, simpan, ganti, hapus. Tampilkan validasi per bidang. |
| Analisis | Kolom tempel, tombol Analisis dan Bersihkan, profil serta patch. | Dukung keyboard. Jangan memicu analisis hanya karena kolom menerima fokus. |
| Panel ringkas | Tier, nama profil, label, skor jika ada, dua alasan dan jumlah mod yang dikenali. | Pasif, tanpa fokus dan klik. Usulan lebar 360-460 piksel logis. Pilih sudut di pengaturan. |
| Detail | Semua kontribusi, efek simulasi, peringatan, ID aturan, versi, waktu dan asumsi. | Dibuka manual dari jendela utama. Referensikan nomor baris tanpa menyimpan teks mentah. |
| Pengaturan | Mode tampilan, shortcut, durasi, izin, versi dan pemberitahuan. | Izinkan mematikan integrasi dengan satu kontrol. Simpan pengaturan lokal. |

> **Contoh panel ketika ada mod asing**
>
> REVIEW  /  Waystone T15  /  Duelist Bleed. Tiga dari empat modifier dikenali. Periksa sendiri baris 12. Chaos Resistance saat ini 10%. Tidak ada skor sampai seluruh modifier dapat dinilai.

### F11   Siklus hasil

Siap lalu memproses, kemudian hasil lengkap, perlu pemeriksaan, atau gagal. Kosongkan panel lama di awal percobaan. Batasi satu analisis aktif. Batalkan setelah 2 detik tanpa pembacaan ulang. Abaikan respons dengan requestId atau revisi profil yang sudah tidak aktif.

Sembunyikan ringkasan setelah 8 detik secara default. Pilihan durasi 4, 8 atau 15 detik. Timer hanya mengubah tampilan. Hapus detail saat profil atau aturan berubah, saat memilih Bersihkan, saat keluar, atau setelah 15 menit.

> **Mode cadangan**
>
> Jika panel mengambil fokus, menahan klik, tertutup oleh fullscreen atau tampil di luar monitor, pengguna dapat beralih ke jendela biasa. Jangan menyiasati batas tampilan dengan injeksi ke game.

<a id="bagian-11"></a>

## 11 · Pisahkan domain dari desktop

Usulan stack untuk tim kecil ialah Tauri 2, React, TypeScript, Rust dan SQLite. Proses kalkulasi harus dapat diuji dengan Jest tanpa desktop, akun GGG atau proses game.

### Tanggung jawab komponen

| Komponen | Tanggung jawab | Batas |
| --- | --- | --- |
| domain / TS | Tipe, validasi profil, parser, simulator resistansi dan evaluator risiko murni. | Tanpa I/O, jam sistem, UI atau state global. |
| rules / JSON | Manifest, versi, pola yang telah ditinjau, domain nilai, ambang dan label. | Bundel lokal, tanpa skrip dinamis atau ekspresi dari pengguna. |
| desktop / Rust | Registrasi shortcut, satu pembacaan native, validasi ukuran, akses DB dan siklus jendela. | Izin minimum. Tidak ada perintah IPC baca clipboard bebas. |
| main / React | Form, buffer tempel, orkestrasi requestId, panggil domain dan tampilkan detail. | Render sebagai teks. Jangan izinkan HTML dari input atau navigasi eksternal. |
| overlay / React | Tampilkan ringkasan terstruktur, posisi dan visibilitas. | Tanpa akses clipboard, DB, sistem berkas atau teks item mentah. |

### Aliran data dan kepercayaan

Mode tempel mengirim buffer langsung ke parser lokal. Pada hotkey yang sah, Rust memeriksa izin dan status tombol lalu membaca sekali. Kirim payload terbatas hanya ke jendela utama tepercaya. Validasi runtime di kedua sisi IPC. Ringkasan ke panel hanya berisi bidang yang diizinkan.

Gunakan capability per jendela dan kebijakan konten lokal. Audit command buatan sendiri secara eksplisit. Jangan mengekspos plugin clipboard atau shell ke JavaScript. Uji shortcut native dan perilaku fokus di perangkat target sebelum menjadikannya jalur utama. [S7, S8]

> **Keputusan arsitektur**
>
> Tidak perlu NestJS, cloud atau akun untuk MVP. Tunda sinkronisasi lintas perangkat sampai ada kebutuhan nyata dan peninjauan privasi.

<a id="bagian-12"></a>

## 12 · Kontrak data dan penyimpanan

Gunakan skema berversi. Pisahkan data yang disimpan, data sementara dan keluaran yang boleh ditampilkan di overlay.

### F12   Data lokal

| Data | Bidang wajib | Siklus hidup |
| --- | --- | --- |
| profiles | id, revision, name, life, res, tiga flag build, avoid, modelSupported, updatedAt. ES dan Armour opsional. | SQLite lokal. Hapus melalui aksi terkonfirmasi. |
| settings | activeProfileId, gamePatch, displayMode, shortcut, consentVersion, corner, duration. | Satu baris. Pulihkan hotkey dalam kondisi mati setelah rollback atau perubahan izin. |
| rulePack | schemaVersion, ruleVersion, patch, locale, status, patterns, weights dan daftar metadata. | Berkas bundel hanya baca. Ganti secara eksplisit saat rilis. |
| AnalysisInput | profile, mods berisi id dan value, issues, ruleVersion. Nilai W1 berupa besar penalti positif. | Objek domain sementara. Hanya diteruskan setelah validasi dan pemetaan profil. |
| AnalysisResult | verdict, score nullable, contributions, alasan, simulasi, coverage. Tambahkan requestId, revisi, waktu dan versi di UI. | RAM. Panel menerima ringkasan. Tidak ada histori input atau hasil di disk. |

### Kontrak fungsi

parse(text, pack) mengembalikan penolakan atau item beserta tier, daftar mod, nomor baris, masalah dan metadata. evaluate(input) harus deterministik untuk paket yang sama. mapSummary(result) hanya memilih bidang aman. Masalah tingkat profil atau paket dipetakan ke issues sebelum evaluasi.

Gunakan kode tetap untuk percabangan. Contoh penolakan adalah EMPTY, OVERSIZE, NOT_WAYSTONE dan UNSUPPORTED_FORMAT. Contoh masalah evaluasi adalah UNKNOWN_MOD, DUPLICATE_MOD, NO_MODS dan PATCH_MISMATCH.

> **Kegagalan penyimpanan**
>
> Gunakan query berparameter, foreign key dan migrasi transaksional. Jika basis data tidak dapat ditulis, tawarkan profil sementara berlabel jelas. Lindungi DB versi lebih baru dari downgrade yang merusak.

<a id="bagian-13"></a>

## 13 · Syarat kualitas yang terukur

Angka berikut adalah sasaran pengujian rilis pribadi. Catat hasil aktual pada build rilis, lengkap dengan OS, perangkat, resolusi, skala, versi game dan mode tampilan.

| ID | Fokus | Kriteria penerimaan |
| --- | --- | --- |
| N01 | Respons dan sumber daya | Setelah pemanasan, p95 dari perintah analisis ke hasil terlihat maksimal 250 ms per jalur, n = 100. Saat idle 10 menit, CPU proses gabungan rata-rata di bawah 1% kapasitas mesin dan working set maksimal 250 MiB. |
| N02 | Aksesibilitas | Kontrol utama dapat dipakai via keyboard. Rasio kontras teks minimal 4,5 banding 1. Label tidak bergantung pada warna. Uji 1080p dan 1440p pada skala 100%, 125% serta 150%. |
| N03 | Kegunaan | Dua sesi pilot berisi masing-masing 10 keputusan. Median dari Ctrl+C sampai keputusan maksimal 5 detik. Pemain menjelaskan alasan utama dengan tepat pada minimal 18 dari 20 keputusan. |
| N04 | Pemulihan | Lulus uji instalasi bersih, peningkatan versi, migrasi gagal dan pemulihan cadangan. Pastikan profil dapat dibuka dan tidak ada izin baru yang aktif sendiri. |

### F13   Siklus hidup paket aturan

Patch dipilih manual dan tetap terlihat. Saat patch baru belum divalidasi, pertahankan halaman pertahanan dasar. Arahkan analisis Waystone ke REVIEW. Hindari klaim bahwa versi game dapat dideteksi otomatis.

Paket harus memiliki bukti sumber untuk pola, anotasi, tanggal tinjauan dan hasil regresi. Rilis awal menargetkan PoE 2 1.0.1 EN. Bila satu pola tidak terbukti pada klien, jangan aktifkan pola tersebut. Teks contoh dari komunitas hanya petunjuk awal. [S4, S5, S9]

> **Prosedur patch baru**
>
> Salin contoh dengan izin, bandingkan struktur, perbarui pola dan metadata, naikkan versi, jalankan seluruh pengujian lalu terbitkan bundel baru. Pisahkan perubahan bobot dari perubahan parser agar regresi dapat ditelusuri.

<a id="bagian-14"></a>

## 14 · Dari prototipe ke rilis pribadi

Estimasi untuk satu developer dengan enam jam fokus per hari. Jam mencakup coding, pengujian dan pencatatan bukti. Waktu menunggu perangkat, sampel atau pengguna pilot dihitung terpisah.

| Tahap | Tiket | Beban | Hasil yang harus terbukti |
| --- | --- | --- | --- |
| S0 | EX-01 s.d. EX-03 | 12 jam | Buktikan format input dan kelayakan panel pada perangkat target. |
| S1 | EX-04 s.d. EX-09 | 36 jam | Tempel teks, pilih profil, lihat alasan dan simulasi resistansi. |
| S2 | EX-10 s.d. EX-14 | 36 jam | Uji jalur hotkey opsional, penyimpanan dan panel di atas game. |
| S3 | EX-15 s.d. EX-18 | 30 jam | Uji data terpisah, lakukan pilot, siapkan paket dan pemulihan. |

### Urutan pengerjaan

Hari 1-2 dipakai untuk validasi awal. Pada hari 3-8, selesaikan alur lokal dengan tempel manual. Pada hari 9-14, integrasikan penyimpanan dan desktop. Hari 15-19 dialokasikan untuk pengujian, pilot dan pengemasan.

> **Estimasi dasar**
>
> 114 jam = 19 hari kerja efektif. Cadangan 25% menghasilkan 142,5 jam atau sekitar 24 hari kerja. Dengan jadwal 12 jam per minggu, targetkan sekitar 12 minggu termasuk cadangan. Hitung ulang setelah S0.

### Hal yang dapat mengubah estimasi

| Kondisi | Tindakan |
| --- | --- |
| OS bermain belum dikonfirmasi | Mulai dari Windows 11 x64 borderless sebagai asumsi. Jika memakai macOS, Wine, CrossOver atau streaming, ulangi uji platform. Jangan menjanjikan kompatibilitas overlay. |
| Sampel terlalu sedikit | Lanjutkan prototipe sintetis. Tunda label dukungan patch dan uji penerimaan sampai sampel tersedia. |
| Waktu pengembangan terbatas | Pertahankan mode tempel dan pertahanan dasar. Tunda shortcut dan panel pasif. Validasi ulang beban kerja dan catat fitur yang dinonaktifkan. |

Nomor tiket konsisten dengan backlog dan matriks pengujian pada paket pengembangan.

<a id="bagian-15"></a>

## 15 · Validasi dan fondasi

S0 mencakup EX-01 sampai EX-03. Tiga tiket berikut memulai S1. Ambil keputusan tentang format klien dan platform sebelum mengunci implementasi native.

| Tiket / jam | Pekerjaan | Syarat selesai |
| --- | --- | --- |
| EX-01 / 3 j | Batas akses | Catat versi kebijakan, izin yang dipakai dan daftar perilaku terlarang. Tetapkan penanggung jawab tinjauan. |
| EX-02 / 5 j | Sampel Waystone | Kumpulkan 30 salinan EN dengan izin. Kunci 20 untuk uji akhir. Buat anotasi independen per baris serta daftar format yang belum didukung. |
| EX-03 / 4 j | Uji platform | Catat OS, mode layar, konflik tombol dan hasil uji fokus. Pilih panel atau jendela biasa. Simpan keputusan teknis. |
| EX-04 / 4 j | Kontrak domain | Kunci tipe data, enum kesalahan, versi paket aturan dan validasi kedua arah. Semua input tak valid punya keluaran terdefinisi. |
| EX-05 / 6 j | Profil dan pertahanan | Profil dalam memori mendukung nilai negatif, batas maksimum per elemen dan celah resistansi. Edit menghapus hasil lama. |
| EX-06 / 9 j | Parser teks EN | Pisahkan metadata, delapan keluarga modifikasi dan baris asing. Uji CRLF, duplikat, tanda negatif serta teks di luar cakupan. |

### Dependensi dan pengujian

| Tiket | Prasyarat | Requirement | Nomor QA |
| --- | --- | --- | --- |
| EX-01 | Tidak ada | G01, G02, G03, G04, G05 | 01, 02, 03, 04 |
| EX-02 | EX-01 | F04, F05, F06, F13 | 09, 10, 11, 12, 22 |
| EX-03 | EX-01 | F03, F10, F11 | 05, 17, 18 |
| EX-04 | EX-02 | F01, F04, F05, F06, F08 | 06, 09, 10, 12, 14 |
| EX-05 | EX-04 | F01, F02, F07 | 06, 07, 08, 13 |
| EX-06 | EX-04 | F04, F05, F06 | 09, 10, 11, 12 |

> **Bukti yang disimpan**
>
> Catatan platform, keputusan izin, contoh yang sudah disanitasi, anotasi, skema domain dan hasil uji. Sampel asli tetap lokal dan terpisah dari repositori publik.

<a id="bagian-16"></a>

## 16 · Kalkulasi dan desktop

EX-07 sampai EX-09 menyelesaikan prototipe S1. Implementasi S2 dimulai setelah alur tempel dan perhitungan dapat diuji secara mandiri.

| Tiket / jam | Pekerjaan | Syarat selesai |
| --- | --- | --- |
| EX-07 / 7 j | Kalkulator dan aturan | Hitung dampak terpisah dari skor. Uji kombinasi, batas kategori, urutan alasan, aturan hindari dan kasus tidak lengkap. |
| EX-08 / 6 j | Alur tempel manual | Hubungkan tempel, analisis dan detail. Hapus hasil kedaluwarsa. Demo semua status dengan data sintetis tanpa game. |
| EX-09 / 4 j | Regresi domain | Jalankan vektor hasil acuan pada Jest. Tambahkan uji invariansi urutan, rentang nilai dan input acak terbatas. |
| EX-10 / 7 j | Penyimpanan lokal | Implementasikan migrasi transaksional, hapus profil, reset dan pemulihan cadangan. Buktikan teks mentah tidak tersimpan. |
| EX-11 / 9 j | Hotkey opsional | Ikat pembacaan ke aksi fisik. Uji tombol ditahan, konflik, izin dicabut, saat sibuk dan kegagalan tanpa baca ulang. |
| EX-12 / 9 j | Panel tanpa fokus | Tampilkan ringkasan pasif. Verifikasi fokus, klik, skala dan multi-monitor. Jika gagal, kirim mode jendela saja. |

### Dependensi dan pengujian

| Tiket | Prasyarat | Requirement | Nomor QA |
| --- | --- | --- | --- |
| EX-07 | EX-05, EX-06 | F07, F08, F09 | 13, 14, 15, 16 |
| EX-08 | EX-07 | F03, F09, F10, F11 | 05, 12, 17, 18 |
| EX-09 | EX-08 | F05, F07, F08, F09 | 10, 13, 14, 15, 16 |
| EX-10 | EX-05, EX-09 | F01, F12, F13 | 07, 19, 20 |
| EX-11 | EX-03, EX-08, EX-10 | G01, G02, G03, F03 | 01, 02, 03, 04, 05 |
| EX-12 | EX-03, EX-08, EX-11 | F09, F10, F11 | 17, 18, 23 |

> **Bila integrasi opsional gagal**
>
> Selesaikan tiket terkait dengan menonaktifkan fitur bermasalah, mendokumentasikan keputusan dan membuktikan jalur cadangan. Jangan menandai pengujian fitur yang dinonaktifkan sebagai lulus.

<a id="bagian-17"></a>

## 17 · Ketahanan dan penerimaan

EX-13 dan EX-14 menutup integrasi S2. S3 membuktikan kelayakan rilis di perangkat pengguna. Semua bukti harus berasal dari build yang akan didistribusikan.

| Tiket / jam | Pekerjaan | Syarat selesai |
| --- | --- | --- |
| EX-13 / 5 j | Versi dan kegagalan | Blokir kesimpulan jika versi salah. Buang respons lama. Sediakan pesan perbaikan dan mode sementara bila basis data gagal. |
| EX-14 / 6 j | Audit integrasi | Uji izin native, akses jaringan, log dan input sintetis saat sesi offline. Lampirkan bukti tanpa data pribadi. |
| EX-15 / 8 j | Uji sampel terpisah | Bandingkan hasil dengan anotasi terkunci. Catat cakupan, salah klasifikasi serta versi. Regresi wajib lulus sebelum pilot. |
| EX-16 / 6 j | Performa dan akses | Ukur latensi, CPU dan memori pada mesin acuan. Uji akses keyboard, kontras, skala dan posisi panel. |
| EX-17 / 10 j | Pilot pribadi | Jalankan dua sesi berisi total 20 keputusan. Catat waktu, koreksi dan salah tafsir. Perbaiki masalah prioritas tinggi. |
| EX-18 / 6 j | Paket dan pemulihan | Uji pemasangan bersih, peningkatan versi dan rollback. Catat versi, batas fitur, hasil uji, kebijakan terbaru dan keputusan rilis. |

### Dependensi dan pengujian

| Tiket | Prasyarat | Requirement | Nomor QA |
| --- | --- | --- | --- |
| EX-13 | EX-10, EX-12 | F06, F11, F12, F13 | 11, 12, 18, 19, 20 |
| EX-14 | EX-11, EX-12, EX-13 | G01, G02, G03, G04, G05 | 01, 02, 03, 04, 19, 21 |
| EX-15 | EX-09, EX-14 | F04, F05, F06, F07, F08, F09, F13 | 09, 10, 11, 12, 13, 14, 15, 16, 22 |
| EX-16 | EX-14 | F03, F10, F11, N01, N02 | 05, 17, 18, 23, 24 |
| EX-17 | EX-15, EX-16 | F02, F09, F10, N03 | 08, 17, 22, 25 |
| EX-18 | EX-17 | G04, G05, F12, F13, N04 | 19, 20, 21, 26 |

> **Definisi selesai untuk setiap tiket**
>
> Review perubahan dan dampak izin, jalankan pengujian terkait, lampirkan bukti tanpa data pribadi dan perbarui spesifikasi jika perilaku berubah. Semua tiket mulai dengan status todo.

<a id="bagian-18"></a>

## 18 · Izin, input dan profil

Gunakan adapter clipboard palsu dengan penghitung panggilan. Ulangi pengujian hotkey pada perangkat target untuk memastikan event native sesuai asumsi.

| ID | Kondisi dan tindakan | Hasil wajib |
| --- | --- | --- |
| QA-01 | Buka aplikasi, tunggu 10 menit, ubah clipboard 20 kali. | Tanpa tindakan manual, jumlah baca clipboard, akses layar dan input ke game semuanya nol. |
| QA-02 | Aktifkan hotkey lalu tahan tombol 3 detik. Lepas dan tekan lagi. | Maksimal satu baca per penekanan fisik yang diterima. Key repeat dan pelepasan tidak memicu pembacaan. |
| QA-03 | Kunci clipboard, picu hotkey. Cabut izin, coba lagi. | Gagal sekali tanpa retry. Setelah dinonaktifkan, tidak ada baca. Tidak ada isi clipboard pada pesan atau log. |
| QA-04 | Kirim permintaan baca dari UI tanpa hotkey. Ubah waktu sistem dan berkas lokal. | Tidak ada perintah IPC untuk baca bebas, tidak ada trigger tidak langsung dan tidak ada aksi ke game. |
| QA-05 | Konflik shortcut atau dua analisis bersamaan. Tempel di kolom aplikasi. | Konflik mematikan shortcut, mode tempel tetap bekerja. Permintaan saat sibuk ditolak tanpa antrean atau pembacaan lagi. |
| QA-06 | Uji profil tanpa nama, angka kosong, NaN, persen di luar batas dan nilai nol yang valid. | Bidang salah ditandai. Nol berbeda dari kosong. Profil tidak sah tidak dapat diaktifkan. |
| QA-07 | Simpan dua profil, ganti profil saat analisis berjalan, lalu buka ulang aplikasi. | Respons lama dibuang dan profil aktif terakhir dipulihkan. Tidak ada hasil sebelumnya yang tampil. |
| QA-08 | Isi Fire 95/75, Cold 62/75 dan Chaos -10/75. | Fire memiliki cadangan 20 poin, Cold kurang 13 dan Chaos kurang 85. Angka negatif dipertahankan. |

> **Kriteria mutlak**
>
> Satu saja pembacaan tanpa tindakan pengguna, satu input yang dikirim ke game atau kebocoran clipboard memblokir rilis jalur yang terdampak.

<a id="bagian-19"></a>

## 19 · Parser dan penilaian

Gunakan sampel klien teranotasi untuk parser serta input sintetis untuk fungsi domain. Uji keduanya secara terpisah agar sumber kesalahan dapat dibedakan.

| ID | Kondisi dan tindakan | Hasil wajib |
| --- | --- | --- |
| QA-09 | Tempel item non-Waystone, dua item, tier tidak didukung, bahasa lain atau teks lebih dari 16 KiB. | Tolak dengan kategori kesalahan yang tepat. Jangan memberi nilai atau menampilkan ulang data non-item. |
| QA-10 | Salin satu item dengan LF, CRLF, spasi ganda dan urutan mod berbeda. | ID dan nilai sama pada semua variasi. Posisi sumber mengikuti input. Skor dan urutan alasan tetap. |
| QA-11 | Pakai mod ganda, baris asing, angka di luar domain, item tak teridentifikasi atau versi paket tidak cocok. | Status REVIEW. Tampilkan alasan yang dikenali, tanpa skor atau rekomendasi lanjut. Baris asing tidak dibuang diam-diam. |
| QA-12 | Uji header tanpa mod, teks terpotong yang terdeteksi, mod berawalan minus dan dua pola yang ambigu. | Kasus tidak lengkap menjadi REVIEW. W1 menyimpan besar pengurangan positif. Tidak ada pencocokan parsial. |
| QA-13 | Untuk W1 sebesar 8, bandingkan Fire 75/75, 70/75 dan 60/75 pada hit 1.000. | Kerusakan akhir 330, 330 dan 400. Perubahan relatif +32%, +10% dan 0%. |
| QA-14 | Uji skor mentah 24, 25, 54, 55 dan 120 melalui fungsi klasifikasi. | Hasil LOW, CAUTION, CAUTION, HIGH dan HIGH. Skor terakhir dibatasi ke 100. |
| QA-15 | Jalankan kombinasi W1+W5 dan W2+W3. Ulang dengan flag profil berbeda. | Setiap bonus muncul tepat sekali. Perubahan profil mengubah kontribusi yang relevan. Tidak ada bonus dari mod duplikat. |
| QA-16 | Tandai W8 untuk dihindari. Tambahkan mod asing pada pengujian kedua. | Data lengkap menghasilkan AVOID. Dengan mod asing, REVIEW menang dan peringatan preferensi tetap ditampilkan. |
| QA-17 | Bandingkan hasil HIGH dengan REVIEW, buka detail lalu ubah profil. | Label, alasan, jumlah mod dan versi terlihat. Detail memperlihatkan kontribusi. Perubahan profil membersihkan hasil. |

> **Kasus tambahan**
>
> Putar urutan modifier, uji batas 29/30 dan 11/12, lalu sisipkan satu baris asing pada setiap sampel valid. Semua kasus sisipan harus masuk REVIEW.

<a id="bagian-20"></a>

## 20 · Desktop dan rilis

Jalankan pada build rilis. Rekam ID kasus, perangkat, versi aturan, hasil aktual, bukti serta status pass, fail, blocked atau not_applicable.

| ID | Kondisi dan tindakan | Hasil wajib |
| --- | --- | --- |
| QA-18 | Uji game borderless, layar penuh eksklusif, monitor dilepas dan respons terlambat. | Panel pasif tidak mengambil fokus. Jika tidak kompatibel, gunakan jendela. Hasil lama tidak menimpa hasil baru. |
| QA-19 | Gunakan teks penanda unik. Periksa DB, log dan berkas diagnostik setelah tutup, hapus profil dan reset. | Tidak ada penanda mentah. Tidak ada data turunan profil terhapus yang bisa diakses dari aplikasi. |
| QA-20 | Simulasikan migrasi gagal, direktori read-only dan versi DB lebih baru. | Tidak menimpa DB. Mode sementara berlabel jelas. Pemulihan memakai cadangan yang sesuai versi. |
| QA-21 | Pantau proses aplikasi saat offline dan jaringan aktif. Tinjau build, izin dan halaman Tentang. | Nol permintaan keluar dari fitur MVP, akses ke file game dan input ke game. Pemberitahuan independensi terlihat. |
| QA-22 | Bandingkan 20 sampel terkunci dengan anotasi independen serta kasus rusak buatan. | Semua baris terhitung, semua nilai yang didukung tepat, nol hasil LOW pada kasus tidak lengkap. Laporkan proporsi hasil lengkap. |
| QA-23 | Gunakan keyboard, skala 100/125/150%, 1080p dan 1440p serta tema monokrom. | Label terbaca tanpa warna, kontras teks minimal 4,5 banding 1, tidak ada teks atau kontrol terpotong. |
| QA-24 | Ulangi 100 analisis hangat per jalur aktif. Ukur idle 10 menit. | Catat p50/p95, CPU dan memori. Bandingkan dengan target N01 dan dokumentasikan perangkat serta versi. |
| QA-25 | Dua sesi, masing-masing 10 keputusan, dengan pengguna sasaran. | Minimal 18 dari 20 keputusan dapat dijelaskan dengan benar. Median waktu dari salin ke keputusan maksimal 5 detik. |
| QA-26 | Pasang rilis baru, uji pemutakhiran, kembali ke versi lama dan lakukan uji singkat offline. | Profil acuan pulih, izin hotkey harus disetujui ulang setelah pemulihan, mode tempel dan tiga hasil contoh berfungsi. |

> **Catatan pengujian**
>
> Semua skenario di dokumen ini merupakan kriteria penerimaan. Belum ada pengujian aplikasi nyata. Kasus yang tidak berlaku perlu alasan dan bukti bahwa fitur terkait benar-benar nonaktif.

<a id="bagian-21"></a>

## 21 · Keputusan rilis dan pemulihan

Rilis hanya jika cakupan aktual terlihat jelas bagi pemain. Keberhasilan memakai data contoh tidak cukup untuk menyatakan dukungan terhadap patch.

### Korpus dan ukuran keberhasilan

Kumpulkan sedikitnya 30 salinan Waystone EN nyata dari patch sasaran tanpa data akun. Gunakan 10 untuk mengembangkan pola dan sisihkan 20 lainnya untuk pemeriksaan akhir. Variasikan tier, rarity dan jumlah modifier. Usahakan ada bukti untuk setiap keluarga. Simpan kasus rusak sintetis terpisah.

Buat anotasi manual sebelum melihat hasil parser. Catat header, metadata, setiap baris mod, ID yang diharapkan, nilai, alasan REVIEW serta hasil acuan. Jika kegagalan membuat aturan diubah, tambahkan sampel pengganti yang belum pernah dipakai sebelum uji akhir berikutnya.

| Ukuran | Keputusan |
| --- | --- |
| Ketepatan | Seluruh baris harus terhitung dan semua ID serta nilai yang didukung harus benar. Tidak boleh ada LOW untuk masukan yang seharusnya REVIEW. |
| Cakupan | Laporkan hasil lengkap dibagi total Waystone valid. Target awal 12 dari 20 atau lebih. Jika kurang, perluas katalog atau rilis sebagai pratinjau parser dan pertahanan saja, tanpa rekomendasi umum. |
| Privasi dan fokus | Kesalahan akses, aksi ke game dan kebocoran data memblokir rilis. Jika gagal hanya pada hotkey atau overlay, nonaktifkan jalur itu dan ulangi uji yang relevan. |
| Kualitas | Semua QA yang berlaku lulus. Target N01-N04 terpenuhi. Tidak ada masalah terbuka yang dapat menyebabkan kehilangan data atau klasifikasi menyesatkan. |

> **Bukti keputusan rilis**
>
> Catat ID build, versi paket, hasil tiap QA, jumlah hasil lengkap, fitur yang dimatikan, masalah yang tersisa, pemeriksa dan tanggal. Gunakan pilihan rilis penuh, rilis terbatas atau tunda.

### Rollback

Sebelum migrasi, buat cadangan lokal berversi. Saat gagal, tutup aplikasi, simpan salinan DB bermasalah untuk pemiliknya, pulihkan build dan cadangan yang cocok lalu ulangi QA-26. Jangan membuka DB baru dengan penulis versi lama. Reset penuh harus mencakup cadangan milik aplikasi setelah konfirmasi.

<a id="bagian-22"></a>

## 22 · Prioritas berikutnya

Tambahkan modul berdasarkan bukti penggunaan. Prioritas pertama ialah memperbaiki cakupan Waystone dan menilai pertukaran gear yang memengaruhi pertahanan.

| Modul | Requirement awal | Bukti penerimaan |
| --- | --- | --- |
| P1 / Perbandingan gear | Tempel item lama dan baru secara manual. Hitung selisih resistansi datar yang didukung pada slot sama. Tahan simulasi untuk interaksi yang belum dimodelkan. | Peringatkan bila salah satu cap tidak tercapai. Tunjukkan affix yang tidak dihitung. Jangan simpulkan DPS. |
| P1 / Farming | Mulai, jeda dan akhiri sesi manual. Input durasi, biaya, mata uang, map selesai, kematian serta loot. | Pisahkan hasil terjual dan estimasi. Cegah hitung ganda. Jelaskan data tanpa harga. |
| P1 / Jurnal kematian | Tautkan catatan manual dengan profil, Waystone dan konteks. Tampilkan frekuensi kematian dan jumlah map terpapar per modifier. | Tampilkan ukuran sampel dan korelasi. Tidak menebak sumber hit terakhir. |
| P1 / Currency | Pilih league dan satuan. Setelah tinjauan API, gunakan agregat per jam dari sumber publik dan cache. Tampilkan jam pembaruan. [S3] | Jangan memberi label real-time. Jika pasangan tidak aktif atau gagal dimuat, pertahankan nilai kosong. |

### Contoh spesifikasi perhitungan farming

Laba terealisasi = hasil penjualan sesi + mata uang yang disimpan langsung - biaya sesi. Laba estimasi menambahkan nilai loot tersisa yang punya harga. Ketika terjual, keluarkan loot dari estimasi. Gunakan satu mata uang dengan waktu valuasi tercatat.

> **Uji penerimaan lanjutan**
>
> Hasil 4,8 Divine dan biaya 1,2 Divine selama 135 menit aktif menghasilkan 3,6 Divine bersih atau 1,6 Divine per jam. Durasi nol harus menghasilkan nilai kosong. Simpan harga historis per sesi agar hasil lama tidak berubah.

<a id="bagian-23"></a>

## 23 · Modul yang perlu validasi

Setiap integrasi baru memerlukan tinjauan ulang kebijakan, hak penggunaan data dan manfaatnya. Modul di bawah belum masuk estimasi 114 jam.

| Modul | Batas tahap pertama | Syarat untuk melanjutkan |
| --- | --- | --- |
| P2 / Buff dan debuff | Mulai dengan kamus manual. Jika diizinkan setelah tinjauan, analisis satu tangkapan lokal per tombol manual. | Jangan gabungkan dengan pembacaan clipboard. Hapus gambar sesudah analisis, sediakan hasil tidak dikenal dan tanpa pemantauan berkala. |
| P2 / Panduan boss | Pemain memilih boss dan fase. Tampilkan tanda serangan, elemen dan respons yang disarankan. | Gunakan panduan yang ditulis sendiri, diberi sumber dan versi. Uji pencarian ketika offline. |
| P2 / Progres build | Checklist upgrade, passive dan prasyarat manual untuk satu archetype. | Target dapat ditandai selesai. Tandai guide usang jika patch berbeda. |
| P2 / Atlas | Pilih tujuan farming dan anggaran secara manual. Tampilkan rute serta alasan yang telah ditinjau. | Validasi jumlah poin dan prasyarat per patch. Jangan mengalokasikan poin di game. |
| P2 / Crafting | Simulasi langkah dan biaya dari item yang ditempel. Tampilkan ketidakpastian hasil. | Tanpa auto-craft. Jangan menampilkan peluang numerik tanpa data bobot yang dapat diverifikasi. |
| P2 / Castle | Untuk league yang didukung, tampilkan status, koneksi dan waktu data terakhir dari API publik. [S3] | Sembunyikan modul untuk league lain. Tangani data basi, rate limit dan tidak tersedianya layanan. |

### Sebelum menambah layanan daring

Tinjau aturan endpoint, autentikasi, identitas aplikasi, cache dan penanganan 429. Bedakan API publik dari data akun yang membutuhkan OAuth. Saat pemeriksaan, pendaftaran aplikasi baru tercatat belum dapat diproses. Jangan mendasarkan MVP pada akses yang belum dimiliki. [S1, S3]

<a id="bagian-24"></a>

## 24 · Sumber dan batas kepastian

Diperiksa pada 24 Desember 2026. Sumber resmi menentukan batas penggunaan. Panduan komunitas membantu merancang contoh dan harus diperiksa lagi pada klien sasaran.

### Kebijakan dan API resmi

[S1   GGG / Third-Party Policy dan Developer Guidelines](https://www.pathofexile.com/developer/docs) — Aplikasi independen, macro, aturan overlay, akses API dan pemberitahuan pihak ketiga.

[S2   GGG / Terms of Use untuk PoE 1 dan PoE 2](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) — Khususnya pasal 6-7 tentang lisensi, otomasi, perubahan klien, ekstraksi situs dan rekayasa balik.

[S3   GGG / API Reference](https://www.pathofexile.com/developer/docs/reference) — Currency Exchange dan Endgame Castles. Periksa cakupan realm dan league sebelum integrasi.

### Acuan gameplay dan format

[S4   Path of Muffins / Waystone Tier 16](https://pathofmuffins.com/items/waystone-tier-16) — Contoh keluarga modifier PoE 2 versi 1.0.1. Bukan sumber pola parser yang siap dirilis.

[S5   POE2WAY / Waystone Search](https://www.poe2way.com/waystone) — Pembanding istilah modifier. Rentang komunitas dapat berbeda menurut tier dan versi.

[S6   Mobalytics / PoE 2 Resistances Explained](https://mobalytics.gg/poe-2/guides/resistances) — Prinsip perhitungan damage berbasis resistansi dan skenario hit tunggal.

[S9   Exiled Bench / Waystone Crafting](https://www.exiledbench.com/blog/poe2-waystone-crafting-guide) — Contoh historis struktur salinan Waystone. Format 0.5.5 hanya referensi, perlu validasi ulang.

### Dokumentasi implementasi

[S7   Tauri 2 / Global Shortcut](https://v2.tauri.app/plugin/global-shortcut/) — Dasar uji penekanan, pelepasan dan registrasi shortcut native.

[S8   Tauri 2 / Capabilities](https://v2.tauri.app/security/capabilities/) — Pembatasan akses per jendela serta pemeriksaan izin command.

> **Pernyataan independensi**
>
> ExiLense adalah proyek independen yang tidak berafiliasi dengan atau didukung oleh Grinding Gear Games. Seluruh skor, target pengujian, estimasi waktu dan keputusan produk merupakan usulan untuk divalidasi.
