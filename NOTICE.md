# 권리와 출처

이 저장소에는 아직 코드·문서 전체에 적용할 라이선스를 선택하지 않았습니다. 공개 열람이 모든 재사용 권한의 부여를 뜻하지는 않습니다.

외부 기사·공식 문서·논문은 각 권리자의 자료입니다. 원문 전문과 PDF는 포함하지 않고 원문 링크, 자료 식별·수집 정보, 필요한 최소 인용과 자체 분석을 제공합니다. 원자료의 공개 접근 가능성과 재배포 허용 여부는 별개입니다.

AI 생성 실험 답변·AI 평가와 기계적으로 조립한 문장은 각 실험 설명에서 구분합니다. 사람의 검증 결과로 표현하지 않습니다. 자료 삭제·정정이나 권리 문제가 있으면 해당 파일과 근거를 명시한 저장소 이슈로 알려주세요.

`crates/journal-pdf`를 빌드한 실행 파일에는 `hayro` 라이브러리에 포함된 PDFium·Foxit 대체 글꼴(Copyright 2014 PDFium Authors)과 Adobe CMap 자료(Copyright 1990-2023 Adobe)가 함께 들어갑니다. 실행 파일을 배포할 때는 `hayro-font`의 `assets/LICENSE_FOXIT`와 `hayro-cmap`의 `assets/LICENSE.txt` 전문을 같이 제공해야 합니다. 이 저장소에는 실행 파일을 올리지 않습니다.

`docs/reader/journal-core.js`와 `crates/`의 명령줄 프로그램에는 외부 Rust 패키지의 코드가 들어갑니다. 아래는 `Cargo.lock`의 버전과 각 패키지가 적어 둔 라이선스 표기(`cargo metadata --offline`의 `license`)입니다. 순서나 구분 기호만 다른 표기는 묶었습니다. 빌드할 때만 쓰는 패키지와 Rust 표준 라이브러리는 뺐습니다. `Cargo.lock`이 바뀌면 이 목록도 고쳐야 합니다.

`journal-core.js`에 들어가는 패키지와 Rust 표준 라이브러리의 라이선스 전문은 [docs/reader/third-party-licenses.txt](docs/reader/third-party-licenses.txt)에 있습니다. `cargo xtask core`가 두 파일을 함께 만듭니다. `journal-core.js`를 다른 곳에 옮기거나 나눠 줄 때는 이 파일도 같이 넣으세요. 저장소의 배부용 ZIP에는 자동으로 들어갑니다. 이 전문은 외부 코드에만 적용되며 저장소 전체의 라이선스가 아닙니다.

`docs/reader/journal-core.js`에 들어가는 패키지 48개:

- MIT OR Apache-2.0: block-buffer 0.12.3, cfg-if 1.0.5, const-oid 0.10.3, crypto-common 0.2.2, digest 0.11.3, equivalent 1.0.3, form_urlencoded 1.2.3, hashbrown 0.17.2, hybrid-array 0.4.16, idna 1.1.0, idna_adapter 1.2.2, indexmap 2.15.0, itoa 1.0.19, percent-encoding 2.3.2, regress 0.12.0, serde 1.0.230, serde_core 1.0.230, serde_json 1.0.157, sha2 0.11.3, smallvec 1.16.7, stable_deref_trait 1.2.1, typenum 1.20.1, url 2.5.9, utf8_iter 1.1.0, utf_types 1.0.0, wasm-bindgen 0.2.130, wasm-bindgen-shared 0.2.130
- Unicode-3.0: icu_collections 2.4.0, icu_locale_core 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, zerofrom 0.1.8, zerotrie 0.2.5, zerovec 0.11.9
- (MIT OR Apache-2.0) AND Unicode-3.0: unicode-ident 1.0.27, unicode-normalization 0.1.26
- MIT: zmij 1.0.23
- MIT OR Apache-2.0 OR Zlib: tinyvec 1.13.3
- MIT OR Unlicense: memchr 2.8.4
- Zlib: foldhash 0.2.0

`journal-hwp`, `journal-law`, `journal-pdf` 실행 파일에 들어가는 패키지 69개(macOS, Linux, Windows를 합친 목록이며, 실행 파일마다 이 가운데 일부가 들어갑니다):

- MIT OR Apache-2.0: arrayvec 0.7.9, bitflags 2.13.2, block-buffer 0.12.3, cfg-if 1.0.5, const-oid 0.10.3, cpufeatures 0.3.2, crypto-common 0.2.2, digest 0.11.3, errno 0.3.15, fastrand 2.5.0, fearless_simd 1.4.0, fnv 1.0.7, font-types 0.12.7, getrandom 0.4.4, hayro-ccitt 0.6.0, hayro-cmap 0.1.2, hayro-font 0.6.0, hayro-interpret 0.10.0, hayro-jbig2 0.5.0, hayro-jpeg2000 0.6.0, hayro-postscript 0.2.0, hayro-syntax 0.10.0, hybrid-array 0.4.16, itoa 1.0.19, kurbo 0.13.2, libc 0.2.192, num-traits 0.2.19, once_cell 1.21.4, polycool 0.4.0, read-fonts 0.47.0, roxmltree 0.21.3, rustc-hash 2.1.5, serde 1.0.230, serde_core 1.0.230, serde_json 1.0.157, sha2 0.11.3, siphasher 1.0.5, skrifa 0.50.0, smallvec 1.16.7, stable_deref_trait 1.2.1, tempfile 3.27.0, typenum 1.20.1, unicode-width 0.2.3, uuid 1.30.0, web-time 1.1.0, windows-link 0.2.1, windows-sys 0.61.2
- MIT: cfb 0.17.0, phf 0.13.1, phf_shared 0.13.1, zmij 1.0.23
- MIT OR Apache-2.0 OR Zlib: bytemuck 1.25.2, miniz_oxide 0.8.9, zune-core 0.5.6, zune-jpeg 0.5.19
- Apache-2.0 OR BSD-3-Clause: moxcms 0.8.2, pxfm 0.2.3
- BSD-3-Clause: alloc-no-stdlib 2.0.4, alloc-stdlib 0.2.4
- MIT OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception: linux-raw-sys 0.12.1, rustix 1.1.7
- Unicode-3.0: yoke 0.8.4, zerofrom 0.1.8
- Zlib: foldhash 0.2.0, zlib-rs 0.6.10
- BSD-3-Clause AND MIT: brotli 8.0.4
- MIT OR Apache-2.0 OR 0BSD: adler2 2.0.1
- MIT OR BSD-3-Clause: brotli-decompressor 5.0.3
- MIT OR Unlicense: memchr 2.8.4
