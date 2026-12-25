# epson-v39ii

Driver em Rust, no espaço do usuário, para o scanner Epson Perfection V39 II (GT-S660, USB `04b8:013f`). Alvo: Ubuntu 26.04 x86_64, com SANE 1.4.0 (`scanimage` e simple-scan 48.1). A fase 2 tem uma interface gráfica própria e, depois, os botões frontais.

## Como trabalhar com o dono do projeto

- Responda em português. Perguntas divertidas, diretas e sem rodeios.
- Explique de forma simples e objetiva, sem analogias com Python. Ele hoje trabalha em Rust: ferramentas novas também em Rust.
- Avance um marco por vez. **Só comece um marco depois que ele aprovar.**

## Estado (2026-12-24)

| Marco | Estado |
|---|---|
| 1. Detecção USB | Pronto (PR 1), testado no scanner real, sem `sudo` |
| 2. Esqueleto SANE com modo simulado | Pronto (PR 3): o scanner real aparece no `scanimage -L` e no simple-scan |
| 3. Firmware e protocolo | `firmware` e `scan` (faixa de 15 mm, cinza, 300 dpi) funcionaram no scanner real, com folha em branco (PR 4, na `main`). Falta o `firmware` cinco vezes seguidas |
| 4. Primeira varredura | Aprovado em 2026-12-23. Página inteira em cor a 300 dpi funcionou no scanner real, pela linha de comando e pelo simple-scan (PR 5). Cancelar no meio e digitalizar de novo também. Cinza pelo SANE, alinhamento das cores e 600 dpi em cor (faixa de 15 mm) conferidos em PNG (PR 6). 1200 e 2400 dpi em cor e o cinza a 600 e 1200 funcionaram em faixas de 5 e 10 mm (PR 6). A página inteira em cor também funcionou a 600, 1200 e 2400 dpi, e o dono aprovou as imagens a olho em 2026-12-24. Faltam testar no scanner o Ctrl+C novo da linha de comando e o cinza a 2400 dpi, convertido da cor. O Epson Scan 2 recusou 4800 dpi, então falta gravação |
| 5. Interface gráfica | Pedida em 2026-12-23. Janela em `crates/v39ii-gui`, em Iced (PR 7, na `main`). Em 2026-12-24 o dono recusou a primeira versão em Iced: quer a janela **igual ao desenho dele** (JPEG e GIF), nos campos e no visual. Ela foi refeita assim, com várias páginas, PDF, PNG, JPEG, JPEG XL, P&B, ajustes, perfis e OCR, e o dono a aprovou em 2026-12-24. A página inteira a 1200 e 2400 dpi com ajustes de imagem e OCR foi salva com o scanner simulado (até 2 GB de memória; JPEG XL, 5 GB) e falta no real. Fora por enquanto: JPEG XL com perdas (os codificadores em Rust são GPL ou AGPL), compressão do PNG |
| 6. Botões frontais | Pedidos em 2026-12-24. Os 4 respondem a `1E 85` no scanner real (2026-12-25). Funcionam com a janela aberta: PDF, E-mail, Copiar e Iniciar. Copiar imprime pelo CUPS desde 2026-12-25, testado só com impressora virtual: o dono não tem impressora instalada. O dono testou os quatro na janela, com o scanner real, em 2026-12-25, inclusive o anexo no e-mail (PR 8) |

O objetivo é um driver próprio que digitaliza, sem o programa da Epson no dia a dia. **Caminho A**, escolhido pelo dono em 2026-12-23: instalar o Epson Scan 2 só para gravar o USB, guardar o firmware e desinstalá-lo quando o nosso driver digitalizar. Não peça para desinstalar antes: ainda faltam capturas.

Esta tabela envelhece: confira `git log origin/main` e os pull requests abertos, e atualize-a ao fechar um marco. Critérios de aceite de cada marco: `docs/plano.md`.

## Decisões em aberto (pergunte, não presuma)

1. **Driver do V39 antigo** ([makkara/epson-v39](https://github.com/makkara/epson-v39), GPL-2+): em 2026-12-25 o dono autorizou ler a documentação dele para achar o comando dos botões. Para outros usos, pergunte. Parte dela veio da análise de binários da Epson. Trate tudo como hipótese a confirmar no V39 II e não copie código: a GPL dele não combina com a licença deste repositório.

## Comandos

```bash
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run -p v39ii-cli -- list          # não exige a regra udev
cargo run -p v39ii-cli -- -v descriptors # abre o scanner e reserva a interface 0
cargo run -p v39ii-cli -- firmware      # envia o firmware e espera o "pronto"
cargo run -p v39ii-cli -- install-firmware # tira o firmware do pacote da Epson em ~/Downloads
cargo run -p v39ii-cli -- buttons       # mostra os botões apertados; não move o carro
cargo run -p v39ii-cli -- scan          # página inteira em cor; move o carro
./packaging/install-udev.sh             # instala a regra udev; pede sudo

cargo build --release && ./packaging/install-sane.sh  # instala o backend SANE; pede sudo
V39II_SIMULATE=1 scanimage -L           # acrescenta um scanner simulado, sem USB
SANE_DEBUG_V39II=1 scanimage -L         # log do driver, de 1 a 4
V39II_SIMULATE=1 cargo run -p v39ii-gui # janela, com o scanner simulado
./packaging/install-gui.sh              # põe a janela nos aplicativos, sem sudo
./packaging/uninstall-sane.sh           # desfaz o install-sane.sh
./packaging/build-deb.sh                # gera o .deb em target/debian; exige o cargo-deb
```

Os testes do Cargo não precisam do scanner. Exige Rust 1.93 ou mais novo.

## Código

- `crates/v39ii-core`: USB (`device.rs`), descritores (`layout.rs`), resolução, modo e área (`params.rs`), protocolo (`protocol.rs`, `recipe.rs`, `transport.rs`), firmware (`firmware.rs`), área em passos e linhas (`plan.rs`), correção de luz (`calibration.rs`), montagem da imagem (`image.rs`), varredura em segundo plano para o SANE (`stream.rs`), PNG aos poucos (`png_file.rs`), scanner simulado (`simulated.rs`) e erros com dica (`error.rs`). Não depende da CLI nem do SANE.
- `crates/v39ii-core/recipes`: as gravações em texto que o driver repete, com `{nome}` nos valores que ele calcula. `testdata` tem os mesmos bytes, tirados direto do pcap, para o scanner emulado conferir.
- `crates/v39ii-cli`: diagnóstico e digitalização pela linha de comando.
- `crates/v39ii-gui`: janela em Iced 0.14, escolhido pelo dono em 2026-12-24. Estado e mensagens (`app.rs`), telas (`view.rs`), cores e formas (`theme.rs`), desenhos pequenos (`drawings.rs`), imagem e recorte com o mouse (`stage.rs`, `crop.rs`), campos e perfis (`settings.rs`), páginas (`pages.rs`), ajustes de imagem (`raster.rs`), arquivos finais (`export.rs`), OCR (`ocr.rs`), digitalização em outra thread (`job.rs`), botões do scanner e a vez de cada um falar com ele (`scanner.rs`), mensagem com anexo (`email.rs`), impressão pelo CUPS (`print.rs`), imagem reduzida (`thumbnail.rs`) e pastas e nomes (`output.rs`). As medidas e cores vêm do desenho do dono: não mude sem ele pedir. Teste também com `ICED_BACKEND=tiny-skia`, o modo sem placa de vídeo, que desenha de outro jeito.
- `crates/sane-v39ii`: `libsane-v39ii.so.1`, a biblioteca que o SANE carrega.
- `packaging`: regra udev, registro no SANE, scripts de instalação e do pacote `.deb`. A receita do pacote fica em `crates/v39ii-gui/Cargo.toml`. Se a janela passar a chamar outro programa ou biblioteca, acrescente lá. Ao mudar as dependências do Cargo, refaça `packaging/deb/licencas-de-terceiros.txt`.

## Regras

- **Não invente protocolo.** Nenhum opcode, handshake ou cabeçalho sem captura USB ou fonte que o comprove. Cada lacuna vira um stub `TODO(protocol-capture)` que devolve erro e diz o que falta capturar.
- **Erro no meio da conversa:** pare de enviar e peça para reconectar o cabo. Ao cancelar, o driver lê o resto da imagem e descarta, como o Epson Scan 2 fez na gravação.
- **Não envie ESC/I direto ao scanner.** Esses comandos circulam entre o Epson Scan 2 e o plugin dele, não no cabo.
- **Nunca versione** firmware (`*.bin`), capturas (`*.pcap`, `*.pcapng`) nem o número de série do scanner. O número de série também não pode aparecer em saídas, logs ou `Debug`.
- **Licença:** Apache 2.0, escolhida pelo dono em 2026-12-25. Não copie código GPL ou AGPL nem acrescente dependência que só exista nessas licenças.
- Sem módulo de kernel: tudo roda no espaço do usuário.
- USB com `nusb` em chamadas bloqueantes. Erros com `thiserror` no núcleo e `anyhow` na CLI. Logs com `tracing`.
- Nas funções exportadas ao SANE: valide ponteiros nulos e não deixe um `panic` atravessar o `extern "C"`.

## Leia antes de mexer

A documentação pública existe em inglês (página principal) e em português, com links entre as duas. **Ao mudar um documento, mude o par:** `README.md` e `README.pt-BR.md`; em `docs/`, `como-foi-feito.md` e `how-it-was-made.md`, `guia-do-codigo.md` e `code-guide.md`, `protocolo.md` e `protocol.md`, `hardware-e-protocolo.md` e `hardware-and-protocol.md`, `captura-usb.md` e `usb-capture.md`, `plano.md` e `plan.md`, `versoes/` e `releases/`. A janela e os comentários do código continuam em português.

- Protocolo do cabo: `docs/protocolo.md`
- USB, udev ou Epson Scan 2: `docs/hardware-e-protocolo.md`
- Backend SANE, marcos ou arquitetura: `docs/plano.md`
- Instalar o Epson Scan 2 ou capturar USB: `docs/captura-usb.md`
- História do projeto, técnicas e guia para outro scanner, para o público: `docs/como-foi-feito.md`. Ao provar algo novo no scanner real, atualize a lista do que está provado
- O código explicado para iniciantes em Rust, para o público: `docs/guia-do-codigo.md`. Ao criar, renomear ou remover um `.rs` ou uma pasta, atualize-o
