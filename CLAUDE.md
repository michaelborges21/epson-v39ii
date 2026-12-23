# epson-v39ii

Driver em Rust, no espaço do usuário, para o scanner Epson Perfection V39 II (GT-S660, USB `04b8:013f`). Alvo: Ubuntu 26.04 x86_64, com SANE 1.4.0 (`scanimage` e simple-scan 48.1). Uma interface gráfica própria e os botões frontais ficam para uma fase 2.

## Como trabalhar com o dono do projeto

- Responda em português. Perguntas divertidas, diretas e sem rodeios.
- Explique Rust de forma simples e objetiva. Ele conhece bem Python e está aprendendo Rust.
- Avance um marco por vez. **Só comece um marco depois que ele aprovar.**

## Estado (2026-12-23)

| Marco | Estado |
|---|---|
| 1. Detecção USB | Pronto (PR 1), testado no scanner real, sem `sudo` |
| 2. Esqueleto SANE com modo simulado | Pronto (PR 3): o scanner real aparece no `scanimage -L` e no simple-scan. Digitalizar ainda falha, como esperado |
| 3. Firmware e protocolo | Em andamento, pelo caminho A (abaixo). Primeira captura USB feita e em análise; o código ainda não começou |
| 4. Primeira varredura | Depois do 3, pelo mesmo caminho |

O objetivo é um driver próprio que digitaliza, sem o programa da Epson no dia a dia. **Caminho A**, escolhido pelo dono em 2026-12-23: instalar o Epson Scan 2 só para gravar o USB, guardar o firmware e desinstalá-lo quando o nosso driver digitalizar. Não peça para desinstalar antes: ainda faltam capturas.

Esta tabela envelhece: confira `git log origin/main` e os pull requests abertos, e atualize-a ao fechar um marco. Critérios de aceite de cada marco: `docs/plano.md`.

## Decisões em aberto (pergunte, não presuma)

1. **Driver do V39 antigo** ([makkara/epson-v39](https://github.com/makkara/epson-v39), GPL-2+): usar ou não a documentação dele como pista. Parte dela veio da análise de binários da Epson. O caminho escolhido parte das capturas. Até a resposta, não use esse material. Mesmo com um sim, não copie código sem decidir a licença.
2. **Licença deste repositório:** ainda não escolhida.

## Comandos

```bash
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run -p v39ii-cli -- list          # não exige a regra udev
cargo run -p v39ii-cli -- -v descriptors # abre o scanner e reserva a interface 0
./packaging/install-udev.sh             # instala a regra udev; pede sudo

cargo build --release && ./packaging/install-sane.sh  # instala o backend SANE; pede sudo
V39II_SIMULATE=1 scanimage -L           # acrescenta um scanner simulado, sem USB
SANE_DEBUG_V39II=1 scanimage -L         # log do driver, de 1 a 4
./packaging/uninstall-sane.sh           # desfaz o install-sane.sh
```

Os testes do Cargo não precisam do scanner. Exige Rust 1.93 ou mais novo.

## Código

- `crates/v39ii-core`: USB (`device.rs`), descritores (`layout.rs`), resolução, modo e área (`params.rs`), scanner simulado (`simulated.rs`) e erros com dica (`error.rs`). Não depende da CLI nem do SANE.
- `crates/v39ii-cli`: diagnóstico pela linha de comando.
- `crates/sane-v39ii`: `libsane-v39ii.so.1`, a biblioteca que o SANE carrega.
- `packaging`: regra udev, registro no SANE e scripts de instalação.

## Regras

- **Não invente protocolo.** Nenhum opcode, handshake ou cabeçalho sem captura USB ou fonte que o comprove. Cada lacuna vira um stub `TODO(protocol-capture)` que devolve erro e diz o que falta capturar.
- **Não envie ESC/I direto ao scanner.** Esses comandos circulam entre o Epson Scan 2 e o plugin dele, não no cabo.
- **Nunca versione** firmware (`*.bin`), capturas (`*.pcap`, `*.pcapng`) nem o número de série do scanner. O número de série também não pode aparecer em saídas, logs ou `Debug`.
- Sem módulo de kernel: tudo roda no espaço do usuário.
- USB com `nusb` em chamadas bloqueantes. Erros com `thiserror` no núcleo e `anyhow` na CLI. Logs com `tracing`.
- Nas funções exportadas ao SANE: valide ponteiros nulos e não deixe um `panic` atravessar o `extern "C"`.

## Leia antes de mexer

- USB, udev ou protocolo: `docs/hardware-e-protocolo.md`
- Backend SANE, marcos ou arquitetura: `docs/plano.md`
- Instalar o Epson Scan 2 ou capturar USB: `docs/captura-usb.md`
