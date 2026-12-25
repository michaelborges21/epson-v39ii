[🇺🇸 English](code-guide.md) · **🇧🇷 Português**

# Guia do código para quem está aprendendo Rust

Quem aprende Rust abre um projeto e procura o `main.rs`. Aqui há **dois**, e boa parte do código não está em nenhum deles. Este guia mostra por onde começar, o que cada pasta guarda e o que cada arquivo `.rs` faz.

Você não precisa ter o scanner. Quase tudo aqui funciona com um scanner simulado.

- [Cadê o `main.rs`?](#cadê-o-mainrs)
- [As palavras que você vai encontrar](#as-palavras-que-você-vai-encontrar)
- [O mapa das pastas](#o-mapa-das-pastas)
- [Por onde começar a ler](#por-onde-começar-a-ler)
- [Uma digitalização, do clique ao PDF](#uma-digitalização-do-clique-ao-pdf)
- [Cada arquivo `.rs`](#cada-arquivo-rs)
- [Conceitos de Rust e onde vê-los](#conceitos-de-rust-e-onde-vê-los)
- [Exercícios sem scanner](#exercícios-sem-scanner)
- [Quero mudar uma coisa: onde mexo?](#quero-mudar-uma-coisa-onde-mexo)

## Cadê o `main.rs`?

O projeto é dividido em quatro partes. Cada parte é um **crate**: um pacote de código Rust que o compilador trata como uma unidade.

| Crate | Arquivo de entrada | O que vira ao compilar |
|---|---|---|
| `v39ii-core` | [`lib.rs`](../crates/v39ii-core/src/lib.rs) | Uma biblioteca, usada pelos outros três |
| `v39ii-cli` | [`main.rs`](../crates/v39ii-cli/src/main.rs) | O programa de terminal `v39ii-cli` |
| `v39ii-gui` | [`main.rs`](../crates/v39ii-gui/src/main.rs) | A janela, `v39ii-gui` |
| `sane-v39ii` | [`lib.rs`](../crates/sane-v39ii/src/lib.rs) | Uma biblioteca que o SANE carrega |

A regra é curta:

- **`main.rs`** é a entrada de um **programa**. Tem a função `main`, e a execução começa nela.
- **`lib.rs`** é a entrada de uma **biblioteca**. Não tem `main`: outro código chama as funções dela.

```mermaid
flowchart TD
    CLI["v39ii-cli<br/>main.rs"] --> CORE["v39ii-core<br/>lib.rs"]
    GUI["v39ii-gui<br/>main.rs"] --> CORE
    SANE["sane-v39ii<br/>lib.rs"] --> CORE
    CORE --> USB[Scanner, pelo USB]
```

As setas vão de quem usa para quem é usado. O terminal, a janela e o SANE precisam falar com o mesmo scanner. Por isso, essa conversa foi escrita uma vez só, no `v39ii-core`, que não sabe quem o chamou.

O [`Cargo.toml`](../Cargo.toml) da raiz reúne os quatro crates em um **workspace**: um grupo compilado junto, com as mesmas versões das dependências e uma só pasta `target`.

## As palavras que você vai encontrar

**De Rust**

- **Módulo:** um pedaço do crate, quase sempre um arquivo. A linha `mod image;` no `lib.rs` inclui o `image.rs`. Sem essa linha, o compilador ignora o arquivo.
- **`pub`:** torna um item visível fora do módulo. Sem `pub`, ele é interno.
- **`pub use`:** mostra um item em outro endereço. É assim que o `lib.rs` do núcleo escolhe o que os outros crates enxergam.
- **Dependência:** um crate de outra pessoa, listado no `Cargo.toml`.

**De scanner**

- **Firmware:** o programa que roda dentro do scanner. O computador o envia sempre que o aparelho é ligado.
- **Carro:** a peça que anda sob o vidro e lê a folha.
- **Dpi:** pontos por polegada. Mais dpi, mais detalhe e arquivo maior.
- **Roteiro:** um arquivo de texto com os comandos a enviar, na ordem. O projeto os guarda em `recipes`.
- **Calibração:** a medida da luz, feita antes de cada página, para a imagem não sair listrada.
- **SANE:** o sistema que os programas de digitalização do Linux usam. Um **backend** é a peça dele que conhece um modelo.

## O mapa das pastas

```text
epson-v39ii/
├── Cargo.toml              o workspace: crates, versões e regras de estilo
├── Cargo.lock              a versão exata de cada dependência
├── crates/                 todo o código Rust
│   ├── v39ii-core/         o núcleo: fala com o scanner
│   │   ├── src/            o código
│   │   ├── recipes/        os roteiros, um por modo gravado
│   │   └── testdata/       bytes gravados do cabo, para os testes conferirem
│   ├── v39ii-cli/          o programa de terminal
│   │   └── src/
│   ├── v39ii-gui/          a janela
│   │   ├── src/
│   │   └── fonts/          letras e ícones embutidos no programa
│   └── sane-v39ii/         a ligação com o SANE
│       ├── build.rs        roda antes da compilação
│       └── src/
├── docs/                   os documentos, como este, em português e em inglês
│   ├── imagens/            a foto da janela usada no README
│   ├── releases/           o que mudou em cada versão, em inglês
│   └── versoes/            o mesmo, em português
├── packaging/              scripts que instalam e que geram o pacote
│   ├── deb/                textos e scripts que vão dentro do .deb
│   ├── desktop/            o atalho da janela no menu de aplicativos
│   ├── sane/               o registro do driver no SANE
│   └── udev/               a permissão para usar o scanner sem sudo
└── target/                 criada pelo Cargo ao compilar; não vai para o Git
```

Cada crate tem também o próprio `Cargo.toml`, com o nome, as dependências e o tipo do resultado.

Na raiz ainda ficam o [`README.md`](../README.md) (instalar e usar, em inglês) e a [versão em português](../README.pt-BR.md), o [`LICENSE`](../LICENSE) e o [`NOTICE`](../NOTICE) (licença e avisos) e o [`CLAUDE.md`](../CLAUDE.md) (regras do projeto para o assistente de código).

## Por onde começar a ler

Não comece pela janela: ela é a maior parte. Siga esta ordem, do mais simples ao mais denso.

1. **[`v39ii-cli/src/buttons.rs`](../crates/v39ii-cli/src/buttons.rs).** Curto e completo: um laço, um `match` e erros com `?`.
2. **[`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs).** Leia `main` e `run`. Você verá um programa inteiro usar o núcleo.
3. **[`v39ii-core/src/lib.rs`](../crates/v39ii-core/src/lib.rs).** O índice do núcleo.
4. **[`v39ii-core/src/params.rs`](../crates/v39ii-core/src/params.rs).** Structs, enums e uma conta fácil, com testes no fim do arquivo.
5. **[`v39ii-core/src/simulated.rs`](../crates/v39ii-core/src/simulated.rs).** O scanner de mentira. Mostra como implementar um trait da biblioteca padrão.
6. **[`v39ii-core/src/transport.rs`](../crates/v39ii-core/src/transport.rs)** e **[`protocol.rs`](../crates/v39ii-core/src/protocol.rs).** A conversa com o scanner.
7. **[`v39ii-gui/src/main.rs`](../crates/v39ii-gui/src/main.rs)** e **[`app.rs`](../crates/v39ii-gui/src/app.rs).** Agora, sim, a janela. No `app.rs`, procure o `enum Message` e a função `handle`.

Deixe o `sane-v39ii` por último: ele conversa com código C e usa `unsafe`.

**Como ler um arquivo daqui.** As linhas `//!` no topo, quando existem, dizem para que ele serve. As linhas `///` explicam o item logo abaixo. Um bloco `#[cfg(test)]`, no fim, traz os testes, que são bons exemplos de uso.

O Cargo transforma esses comentários em um site, com busca e links:

```bash
cargo doc --workspace --no-deps --document-private-items --open
```

## Uma digitalização, do clique ao PDF

O caminho de uma página pela janela, com o arquivo responsável por cada passo:

| Passo | O que acontece | Arquivo |
|---|---|---|
| 1 | O botão **Digitalizar** vira a mensagem `Message::Scan` | [`view.rs`](../crates/v39ii-gui/src/view.rs) |
| 2 | `App::handle` recebe a mensagem, e `App::start` monta o pedido: área, cor e dpi | [`app.rs`](../crates/v39ii-gui/src/app.rs) |
| 3 | `Job::start` abre outra thread, para a janela não congelar, e cria um PNG temporário | [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| 4 | A vez de usar o scanner é reservada, e a consulta aos botões espera | [`scanner.rs`](../crates/v39ii-gui/src/scanner.rs) |
| 5 | O firmware é achado no disco e conferido | [`firmware.rs`](../crates/v39ii-core/src/firmware.rs) |
| 6 | O scanner é procurado no USB e aberto | [`device.rs`](../crates/v39ii-core/src/device.rs) |
| 7 | A área em milímetros vira passos do motor e linhas do sensor | [`plan.rs`](../crates/v39ii-core/src/plan.rs) |
| 8 | O roteiro é lido e seguido, comando a comando | [`recipe.rs`](../crates/v39ii-core/src/recipe.rs), [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| 9 | Cada comando passa pelo cabo como bytes | [`transport.rs`](../crates/v39ii-core/src/transport.rs) |
| 10 | A luz é medida, e a correção é calculada | [`calibration.rs`](../crates/v39ii-core/src/calibration.rs) |
| 11 | Os blocos crus viram linhas de imagem, avisadas por `Event::Rows` | [`image.rs`](../crates/v39ii-core/src/image.rs) |
| 12 | As linhas vão para o PNG e para a imagem reduzida da tela | [`job.rs`](../crates/v39ii-gui/src/job.rs), [`thumbnail.rs`](../crates/v39ii-gui/src/thumbnail.rs) |
| 13 | A página pronta entra na fila | [`app.rs`](../crates/v39ii-gui/src/app.rs), [`pages.rs`](../crates/v39ii-gui/src/pages.rs) |
| 14 | **Salvar Documento** aplica os ajustes, lê o texto (OCR) e grava o PDF | [`export.rs`](../crates/v39ii-gui/src/export.rs), [`raster.rs`](../crates/v39ii-gui/src/raster.rs), [`ocr.rs`](../crates/v39ii-gui/src/ocr.rs) |

Com o scanner simulado, os passos 4 a 11 são trocados pelo [`simulated.rs`](../crates/v39ii-core/src/simulated.rs). O resto do código é o mesmo.

**Os outros dois caminhos:**

- **Terminal:** o `v39ii-cli` chama a mesma função `Scanner::scan` e grava o PNG ele mesmo.
- **SANE:** o programa pede a imagem aos poucos, no ritmo dele. Por isso o caminho é outro, `Scanner::start_scan`, com uma fila entre as duas pontas, feita em [`stream.rs`](../crates/v39ii-core/src/stream.rs).

## Cada arquivo `.rs`

Os nomes são em inglês, como é comum em código. A tradução vem em itálico.

### `v39ii-core`: o núcleo

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`lib.rs`](../crates/v39ii-core/src/lib.rs) | *Biblioteca.* A entrada do crate: lista os módulos e escolhe o que é público | `pub use` |
| [`params.rs`](../crates/v39ii-core/src/params.rs) | *Parâmetros.* O pedido da pessoa: cor ou cinza, dpi e área. Calcula o tamanho da imagem | `ScanSettings`, `Area` |
| [`device.rs`](../crates/v39ii-core/src/device.rs) | *Aparelho.* Acha o scanner no USB, abre e oferece as operações principais | `find_scanners`, `Scanner` |
| [`layout.rs`](../crates/v39ii-core/src/layout.rs) | *Disposição.* Lê a descrição USB do aparelho e confere se ela é a esperada | `Layout`, `bulk_pair` |
| [`transport.rs`](../crates/v39ii-core/src/transport.rs) | *Transporte.* Envia e recebe bytes. É a peça que os testes trocam por um scanner emulado | `trait Transport` |
| [`firmware.rs`](../crates/v39ii-core/src/firmware.rs) | *Firmware.* Acha o arquivo da Epson no disco, ou o tira do pacote baixado, e confere se é o certo, antes de qualquer envio | `Firmware::load` |
| [`recipe.rs`](../crates/v39ii-core/src/recipe.rs) | *Receita.* Transforma o texto de um roteiro em uma lista de passos | `parse`, `Step` |
| [`plan.rs`](../crates/v39ii-core/src/plan.rs) | *Plano.* Escolhe o roteiro e converte milímetros em passos do motor e linhas | `ScanPlan`, `Source` |
| [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) | *Protocolo.* Conduz a conversa: envia, confere a resposta e para no primeiro erro | `Protocol`, `Event`, `Button` |
| [`calibration.rs`](../crates/v39ii-core/src/calibration.rs) | *Calibração.* Calcula a correção de luz de cada pixel | `Calibration` |
| [`image.rs`](../crates/v39ii-core/src/image.rs) | *Imagem.* Junta as duas metades do sensor, alinha as cores e reduz a resolução | `Assembler` |
| [`stream.rs`](../crates/v39ii-core/src/stream.rs) | *Fluxo.* Digitaliza em outra thread e entrega a imagem por uma fila, para o SANE | `ImageStream` |
| [`png_file.rs`](../crates/v39ii-core/src/png_file.rs) | *Arquivo PNG.* Cria um PNG que recebe as linhas aos poucos | `create_png` |
| [`simulated.rs`](../crates/v39ii-core/src/simulated.rs) | *Simulado.* Gera uma imagem de teste, sem USB | `SimulatedScan` |
| [`error.rs`](../crates/v39ii-core/src/error.rs) | *Erro.* Todos os erros do núcleo e a dica de cada um | `enum Error`, `hint` |
| [`protocol_tests.rs`](../crates/v39ii-core/src/protocol_tests.rs) | *Testes do protocolo.* Um scanner emulado compara o driver com a gravação real. Só é compilado nos testes | `Emulator` |

### `v39ii-cli`: o terminal

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`main.rs`](../crates/v39ii-cli/src/main.rs) | *Principal.* Lê os argumentos, chama o núcleo, mostra a porcentagem e trata o Ctrl+C | `enum Command`, `run`, `scan` |
| [`buttons.rs`](../crates/v39ii-cli/src/buttons.rs) | *Botões.* O comando `buttons`: mostra por 30 segundos o que é apertado no scanner | `run` |

### `v39ii-gui`: a janela

A janela usa o [Iced](https://iced.rs), uma biblioteca de interfaces em Rust. Ele organiza o programa em um ciclo:

```mermaid
flowchart LR
    E["Estado<br/>struct App"] -->|view desenha| T[Tela]
    T -->|clique vira Message| U["update muda o estado"]
    U --> E
```

A tela nunca muda sozinha. Ela é sempre o desenho do estado atual.

**O centro**

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`main.rs`](../crates/v39ii-gui/src/main.rs) | *Principal.* Configura a janela e entrega o controle ao Iced | `iced::application` |
| [`app.rs`](../crates/v39ii-gui/src/app.rs) | *Aplicativo.* O estado e a reação a cada mensagem. É o cérebro da janela | `App`, `Message`, `handle` |
| [`settings.rs`](../crates/v39ii-gui/src/settings.rs) | *Ajustes.* Os campos do painel e os perfis guardados no disco | `Settings`, `Profile` |
| [`pages.rs`](../crates/v39ii-gui/src/pages.rs) | *Páginas.* Cada página digitalizada e o que falta refazer quando um ajuste muda | `Page`, `Preview` |

**O que aparece na tela**

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`view.rs`](../crates/v39ii-gui/src/view.rs) | *Visão.* Monta a tela: painel, botões, lista de páginas, menus e perguntas | `App::view` |
| [`theme.rs`](../crates/v39ii-gui/src/theme.rs) | *Tema.* Cores, letras e formas | `dark` |
| [`drawings.rs`](../crates/v39ii-gui/src/drawings.rs) | *Desenhos.* O ícone do scanner, o cartão tracejado e a roda de espera | `enum Drawing` |
| [`stage.rs`](../crates/v39ii-gui/src/stage.rs) | *Palco.* A área central: imagem, aproximação e gestos do mouse | `Stage`, `Viewpoint` |
| [`crop.rs`](../crates/v39ii-gui/src/crop.rs) | *Recorte.* As contas do retângulo que o mouse desenha sobre o vidro | `grab`, `drag` |

**A digitalização**

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`job.rs`](../crates/v39ii-gui/src/job.rs) | *Trabalho.* Digitaliza em outra thread, conta o progresso e permite cancelar | `Job` |
| [`scanner.rs`](../crates/v39ii-gui/src/scanner.rs) | *Scanner.* Consulta os botões da frente e garante que só um uso do scanner aconteça por vez | `buttons`, `reserve` |
| [`thumbnail.rs`](../crates/v39ii-gui/src/thumbnail.rs) | *Miniatura.* Reduz a imagem enquanto ela chega, sem guardar a página inteira na memória | `Thumbnail` |

**O que sai**

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`raster.rs`](../crates/v39ii-gui/src/raster.rs) | *Imagem em pixels.* Aplica brilho, contraste, gama, alinhamento e limpeza do fundo | `Raster`, `Look` |
| [`export.rs`](../crates/v39ii-gui/src/export.rs) | *Exportar.* Grava PDF, PNG, JPEG e JPEG XL | `Export::run` |
| [`ocr.rs`](../crates/v39ii-gui/src/ocr.rs) | *Reconhecimento de texto.* Chama o programa Tesseract e lê as palavras que ele achou | `read`, `Word` |
| [`output.rs`](../crates/v39ii-gui/src/output.rs) | *Saída.* Pastas, nomes livres e arquivos temporários | `TempImage`, `write_whole` |
| [`email.rs`](../crates/v39ii-gui/src/email.rs) | *E-mail.* Abre uma mensagem com o arquivo anexado | `compose` |
| [`print.rs`](../crates/v39ii-gui/src/print.rs) | *Imprimir.* Acha a impressora e envia o arquivo | `printer`, `send` |

### `sane-v39ii`: a ligação com o SANE

O SANE é escrito em C. Este crate vira um arquivo `.so`, uma biblioteca que os programas carregam enquanto rodam.

| Arquivo | O que faz | Procure por |
|---|---|---|
| [`lib.rs`](../crates/sane-v39ii/src/lib.rs) | *Biblioteca.* A entrada. Traduz os erros do núcleo para os números do SANE | `status_from` |
| [`ffi.rs`](../crates/sane-v39ii/src/ffi.rs) | *Interface com outra linguagem.* As funções que o C chama | `sane_v39ii_start`, `guard` |
| [`devices.rs`](../crates/sane-v39ii/src/devices.rs) | *Aparelhos.* A lista de scanners no formato do SANE. Abre o real ou o simulado | `Device`, `DeviceList` |
| [`handle.rs`](../crates/sane-v39ii/src/handle.rs) | *Alça.* Um scanner aberto por um programa: ajustes, leitura e cancelamento | `Handle` |
| [`options.rs`](../crates/sane-v39ii/src/options.rs) | *Opções.* O que o programa mostra para escolher: modo, resolução e área | `descriptor`, `get` |
| [`sys.rs`](../crates/sane-v39ii/src/sys.rs) | *Sistema.* Os tipos do SANE escritos em Rust. Foi gerado por uma ferramenta: não edite | |
| [`build.rs`](../crates/sane-v39ii/build.rs) | *Construção.* O Cargo o executa antes de compilar o crate, para ajustar o arquivo final | `main` |

O `build.rs` também tem uma função `main`, mas não é um programa para usar: só o Cargo o chama.

## Conceitos de Rust e onde vê-los

Do básico ao avançado. Abra o arquivo e procure o nome da última coluna.

| Conceito | O que é | Onde ver |
|---|---|---|
| `struct` e `impl` | Dados com nome e as funções deles | `ScanSettings` em [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `enum` e `match` | Um valor entre opções fixas. O `match` obriga a tratar todas | `ColorMode` em [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `enum` com dados | Cada opção carrega o que precisa | `Part` em [`recipe.rs`](../crates/v39ii-core/src/recipe.rs) |
| `Option` e `let … else` | Um valor que pode faltar, com saída antecipada | `save_reading` em [`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs) |
| `Result` e `?` | Erro como valor. O `?` devolve o erro a quem chamou | `run` em [`buttons.rs`](../crates/v39ii-cli/src/buttons.rs) |
| Erro próprio | Um enum em que cada erro tem uma mensagem | `Error` em [`error.rs`](../crates/v39ii-core/src/error.rs) |
| Iteradores | Uma sequência tratada em etapas | `find_scanners` em [`device.rs`](../crates/v39ii-core/src/device.rs) |
| Trait próprio | Um contrato que tipos diferentes cumprem | `Transport` em [`transport.rs`](../crates/v39ii-core/src/transport.rs) |
| Trait padrão | O seu tipo passa a funcionar com código já pronto | `impl Read` em [`simulated.rs`](../crates/v39ii-core/src/simulated.rs) |
| Genéricos | Um código que serve a vários tipos | `Protocol<T: Transport>` em [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| `Box<dyn Trait>` | Um valor cujo tipo só se conhece ao rodar | `Device::start_scan` em [`devices.rs`](../crates/sane-v39ii/src/devices.rs) |
| Closure | Uma função sem nome, passada como argumento | `on_event` em [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| Tempo de vida (`'a`) | Garante que uma referência não dure mais que o dado | `Event<'a>` em [`protocol.rs`](../crates/v39ii-core/src/protocol.rs) |
| `Drop` | Código que roda quando o valor deixa de existir | `TempImage` em [`output.rs`](../crates/v39ii-gui/src/output.rs) |
| Threads e canais | Tarefas ao mesmo tempo, ligadas por uma fila | `start` em [`stream.rs`](../crates/v39ii-core/src/stream.rs) |
| `Arc` e `Mutex` | Um dado de várias threads, usado por uma de cada vez | `Shared` em [`job.rs`](../crates/v39ii-gui/src/job.rs) |
| `include_str!` | Um arquivo de texto embutido no programa ao compilar | `COLOR_300` em [`plan.rs`](../crates/v39ii-core/src/plan.rs) |
| Testes | Funções com `#[test]`, ao lado do código | O fim de [`params.rs`](../crates/v39ii-core/src/params.rs) |
| `unsafe` e C | Trechos em que o compilador confia em você | [`ffi.rs`](../crates/sane-v39ii/src/ffi.rs) |

O `unsafe` só existe no `sane-v39ii`. Nos outros três crates, a linha `unsafe_code = "forbid"` do [`Cargo.toml`](../Cargo.toml) faz o compilador recusá-lo.

## Exercícios sem scanner

Prepare o projeto com Rust 1.93 ou mais novo:

```bash
git clone https://github.com/michaelborges21/epson-v39ii
cd epson-v39ii
cargo test --workspace
```

> **Se você tem o scanner, deixe-o desconectado durante os exercícios.** O último estraga um comando de propósito.

Para desfazer as mudanças de um exercício, use `git restore crates`. O comando apaga tudo o que você alterou em `crates` e ainda não gravou em um commit.

### 1. Veja a janela funcionar

```bash
V39II_SIMULATE=1 cargo run -p v39ii-gui
```

Aperte F4, que faz o papel do botão **Iniciar**. Depois, ache em [`app.rs`](../crates/v39ii-gui/src/app.rs) onde o F4 vira `Button::Start`.

### 2. Mude uma cor e quebre um teste

Em [`simulated.rs`](../crates/v39ii-core/src/simulated.rs), a lista `BARS` tem as cores da imagem de teste. Troque a segunda, `[255, 255, 0]`, por `[255, 128, 0]`. Rode a janela de novo: o amarelo virou laranja. Agora, os testes:

```bash
cargo test -p v39ii-core simulated
```

Um deles falha e mostra `left: [255, 128, 0]` e `right: [255, 255, 0]`: o que veio e o que ele esperava. Ache esse teste no fim do arquivo.

### 3. Escreva um teste

Quantos pixels tem um quadrado de uma polegada (25,4 mm), em cinza, a 75 dpi? No fim de [`params.rs`](../crates/v39ii-core/src/params.rs), dentro de `mod tests`, escreva um teste que confira a largura e os bytes por linha.

```bash
cargo test -p v39ii-core params
```

<details>
<summary>Uma resposta</summary>

```rust
#[test]
fn one_inch_square_in_gray() {
    let settings = ScanSettings {
        mode: ColorMode::Gray,
        dpi: 75,
        area: Area {
            left: 0.0,
            top: 0.0,
            right: 25.4,
            bottom: 25.4,
        },
    };
    let size = settings.image_size();
    assert_eq!(size.width, 75);
    assert_eq!(size.bytes_per_line, 75);
}
```

Em cor, os bytes por linha seriam 225: três por pixel.

</details>

### 4. Deixe o compilador guiar você

Em [`protocol.rs`](../crates/v39ii-core/src/protocol.rs), acrescente um botão inventado no fim do `enum Button`:

```rust
    /// Botão inventado.
    Power,
```

```bash
cargo check --workspace --keep-going
```

O compilador aponta os dois `match` que não tratam o botão novo, um no terminal e outro na janela. É assim que se muda um projeto grande em Rust sem esquecer um canto.

### 5. Veja a gravação proteger o driver

Em [`recipes/cinza300.txt`](../crates/v39ii-core/recipes/cinza300.txt), ache a primeira linha com `1e 84` e troque por `04` o `03` que vem logo depois do primeiro `>`. O trecho fica assim:

```text
1e 84  < 06  > 04 00 00 fc 1f 02 00 01 00 00
```

```bash
cargo test -p v39ii-core replays
```

O teste `replays_gray_300` falha: o scanner emulado compara cada byte com a gravação do scanner real. **Desfaça com `git restore crates` antes de reconectar o scanner.** Um comando errado pode forçar o motor.

## Quero mudar uma coisa: onde mexo?

| Quero mudar | Comece por |
|---|---|
| Um texto ou botão da janela | [`view.rs`](../crates/v39ii-gui/src/view.rs) |
| O que acontece ao clicar | `handle`, em [`app.rs`](../crates/v39ii-gui/src/app.rs) |
| Uma cor da janela | [`theme.rs`](../crates/v39ii-gui/src/theme.rs) |
| Um ajuste de imagem | [`raster.rs`](../crates/v39ii-gui/src/raster.rs) |
| Um formato de arquivo | [`export.rs`](../crates/v39ii-gui/src/export.rs) |
| Um comando do terminal | [`v39ii-cli/src/main.rs`](../crates/v39ii-cli/src/main.rs) |
| Uma mensagem de erro ou a dica dela | [`error.rs`](../crates/v39ii-core/src/error.rs) |
| Uma opção que o SANE mostra | [`options.rs`](../crates/sane-v39ii/src/options.rs) |
| A conversa com o scanner | [protocolo.md](protocolo.md) primeiro, código depois |

Antes de enviar uma mudança, rode:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Para continuar

- [Como se fez e como se faz](como-foi-feito.md): a história do driver e as decisões por trás do código.
- [protocolo.md](protocolo.md): os comandos do scanner.
- [O livro oficial de Rust](https://doc.rust-lang.org/book/), em inglês, para os conceitos da tabela.
