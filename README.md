# epson-v39ii

Driver em Rust, no espaço do usuário, para o scanner Epson Perfection V39 II (GT-S660) no Linux.

Projeto independente, sem vínculo com a Epson.

Quer saber como ele nasceu, ou fazer o mesmo com outro scanner? Leia [Como se fez e como se faz](docs/como-foi-feito.md).

**Estado:** marco 4, em teste. O driver digitaliza em cor e em cinza, de 75 a 2400 dpi, pela linha de comando, pelo `scanimage` e pelo simple-scan (Digitalizador de Documentos). No scanner real, a página inteira em cor a 300 dpi já saiu pela linha de comando e pelo simple-scan. De 600 a 2400 dpi, faixas de 5 a 15 mm também saíram certas, e a página inteira em cor terminou sem erro. A de 2400 dpi leva quase 7 minutos.

## Instalar

O pacote `.deb` instala tudo de uma vez: a janela no menu de aplicativos, o `v39ii-cli`, o backend SANE e a permissão de acesso ao scanner. É para Ubuntu 26.04, x86_64.

Se você já usou os scripts `install-*.sh`, desfaça-os **antes** de instalar o pacote. Sem isso, o menu continua abrindo a janela antiga:

```bash
./packaging/uninstall-gui.sh
./packaging/uninstall-sane.sh
sudo rm -f /etc/udev/rules.d/65-epson-v39ii.rules
```

Depois, dê dois cliques no arquivo ou rode, na pasta dele:

```bash
sudo apt install ./epson-v39ii_*_amd64.deb
```

O firmware `esfw0282.bin` é da Epson e não vem no pacote. Copie-o do Epson Scan 2 para `~/v39ii-firmware`.

Para remover: `sudo apt purge epson-v39ii`.

### Gerar o pacote

```bash
sudo apt install cargo dpkg-dev
cargo install cargo-deb --locked
./packaging/build-deb.sh         # o arquivo sai em target/debian
```

A receita fica em `crates/v39ii-gui/Cargo.toml`, em `[package.metadata.deb]`. A versão vem do `Cargo.toml` da raiz.

### Instalar sem o pacote

Para desenvolver, os scripts instalam direto do código compilado. Não os use junto com o pacote: os dois gravam o backend SANE no mesmo lugar.

```bash
sudo apt install cargo acl sane-utils
cargo build --release
./packaging/install-udev.sh
./packaging/install-sane.sh
```

Os scripts pedem `sudo` só para copiar arquivos e recarregar a regra udev. A regra libera o scanner para quem está com a sessão aberta no computador e para o grupo `scanner`.

## Usar

Sem `sudo`. Com o pacote instalado, troque `./target/release/v39ii-cli` por `v39ii-cli`:

```bash
./target/release/v39ii-cli list
./target/release/v39ii-cli descriptors
```

- `list` mostra os scanners conectados. Funciona mesmo sem a regra udev.
- `descriptors` abre o scanner, reserva a interface 0 e mostra os endpoints.
- `-v` mostra o passo a passo.

### Digitalizar pela linha de comando

Feche o Epson Scan 2 e o simple-scan, ponha a folha no vidro e rode:

```bash
./target/release/v39ii-cli scan                          # página inteira, cor, 300 dpi
./target/release/v39ii-cli scan --mode gray --dpi 150 -o folha.png
./target/release/v39ii-cli scan --height 15              # só uma faixa de 15 mm
```

O firmware `esfw0282.bin` é enviado sozinho quando falta. Ele é procurado em `~/v39ii-firmware` e em `/usr/share/epsonscan2`; outro lugar, só no `v39ii-cli`, com `--firmware caminho`.

Com `--readings pasta`, o `scan` guarda os dados crus da calibração, para diagnóstico.

**Se o scanner travar:** o driver para de enviar comandos no primeiro erro. Tire o cabo USB, espere 10 segundos e reconecte. No `v39ii-cli scan`, o Ctrl+C descarta a imagem, mas o scanner termina a página; um segundo Ctrl+C sai na hora e exige reconectar o cabo. No simple-scan e no `scanimage`, cancelar funciona, mas o scanner termina a página antes de aceitar outra.

### Digitalizar pela janela

Com o pacote, abra "Epson V39 II" nos aplicativos. Sem ele:

```bash
cargo build --release
./packaging/install-gui.sh       # não pede sudo; põe "Epson V39 II" nos aplicativos
```

Ou, sem instalar, rode `./target/release/v39ii-gui`.

1. Escolha um **perfil** ou ajuste os campos. O botão ao lado guarda os ajustes no perfil.
2. **Prévia** (Ctrl+P) lê o vidro inteiro. Arraste sobre ela para desenhar o recorte, ou escolha um tamanho, como A4.
3. **Digitalizar** (Ctrl+Enter) acrescenta uma página à fila. Arraste as páginas para mudar a ordem, gire ou exclua cada uma.
4. **Salvar Documento** (Ctrl+S) grava direto em `~/Documentos/Digitalizações`. A seta ao lado tem **Salvar como…** e a troca de pasta.

Os formatos são PDF, PNG, JPEG e JPEG XL (só sem perdas). Os ajustes de imagem (brilho, contraste, gama, alinhamento e limpeza do fundo) valem para todas as páginas e não mexem no que já foi lido. A cor e a resolução ficam presas à página quando ela é digitalizada.

O texto pesquisável no PDF (OCR) usa o Tesseract. O pacote `.deb` já o traz; sem o pacote, instale à parte:

```bash
sudo apt install tesseract-ocr tesseract-ocr-por
```

**Botões do scanner**, com a janela aberta (também minimizada), da esquerda para a direita:

- **PDF:** digitaliza com os ajustes da tela e salva um PDF só com essa página na pasta de destino.
- **E-mail:** faz o mesmo e abre uma mensagem com o PDF anexado. Alguns programas e o e-mail no navegador ignoram o anexo; nesse caso, arraste o arquivo da pasta.
- **Copiar:** imprime a página na impressora padrão do sistema, sem deixar arquivo. Só reduz o que não cabe na folha. Sem impressora instalada, avisa e não digitaliza.
- **Iniciar:** faz o mesmo que **Digitalizar**.

Ao abrir a janela com o scanner recém-ligado, espere uns 10 segundos: os botões só respondem depois do firmware. Se eles pararem de responder, reconecte o cabo.

Ctrl com a roda do mouse aproxima a imagem. Ctrl + e Ctrl − mudam o tamanho da interface.

Ao cancelar ou fechar no meio, a janela espera o scanner terminar a página, para o carro voltar à origem.

Para experimentar sem o scanner: `V39II_SIMULATE=1 ./target/release/v39ii-gui`. Nesse modo, F1 a F4 fazem o papel dos quatro botões.

### Nos programas de digitalização

```bash
scanimage -L
```

A lista deve mostrar `Epson Perfection V39 II`. Para digitalizar, use o simple-scan ou, trocando o nome pelo que apareceu na lista:

```bash
scanimage -d v39ii:usb:001:015 --mode Color --resolution 300 --format=png -o digitalizacao.png
```

Para testar sem o scanner, ligue o simulado. Ele não usa o USB:

```bash
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o teste.png
V39II_SIMULATE=1 simple-scan
```

A imagem tem barras coloridas em cima, um degradê embaixo e um quadrado preto no canto superior esquerdo.

### Desinstalar o que veio dos scripts

```bash
./packaging/uninstall-gui.sh
./packaging/uninstall-sane.sh
sudo rm /etc/udev/rules.d/65-epson-v39ii.rules   # só se quiser tirar também a permissão
```

## Descritores esperados

| Campo | Valor |
|---|---|
| ID USB | `04b8:013f` |
| Classe | `ff/ff/ff` |
| Interface | 0, alternate setting 0 |
| Bulk IN | `0x81`, 512 bytes |
| Bulk OUT | `0x02`, 512 bytes |

Não há endpoint de interrupção.

## Problemas comuns

| Mensagem | O que fazer |
|---|---|
| `nenhum Epson V39 II (04b8:013f) encontrado` | Confira o cabo e veja se `lsusb` mostra `04b8:013f`. |
| `sem permissão para abrir ...` | Reconecte o cabo. Se continuar, instale o pacote ou rode `./packaging/install-udev.sh`. Por SSH, entre no grupo `scanner`. |
| `o scanner está em uso por outro programa` | Feche o Epson Scan 2, o simple-scan ou outro programa de digitalização. |
| `scanimage -L` não mostra o V39 II | Rode `SANE_DEBUG_DLL=3 scanimage -L 2>&1 \| grep v39ii` e veja se a biblioteca foi carregada. |
| `Error during device I/O` ao digitalizar | Rode com `SANE_DEBUG_V39II=1` para ver a causa. Se não for falta do firmware, reconecte o cabo. |
| `resposta inesperada` ou `tempo esgotado` | Tire o cabo USB, espere 10 segundos e reconecte. A mensagem diz em que comando parou. |

O SANE só repassa um código de erro. Para ver a mensagem completa do driver, use `SANE_DEBUG_V39II=1` (até `4` para mais detalhes).

Para conferir a permissão, use `getfacl` no caminho que o `list` mostra. Seu usuário deve aparecer com `rw-`.

## Organização

- `crates/v39ii-core`: acesso USB e erros, sem depender da linha de comando nem do SANE.
- `crates/v39ii-cli`: o programa `v39ii-cli`.
- `crates/v39ii-gui`: a janela de digitalização.
- `crates/sane-v39ii`: a biblioteca `libsane-v39ii.so.1`, que o SANE carrega.
- `packaging`: a regra udev, o registro no SANE, os scripts de instalação e o do pacote `.deb`.

### Bindings do SANE

`crates/sane-v39ii/src/sys.rs` descreve em Rust os tipos do `sane.h`. Ele foi gerado do `sane.h` 1.4.0 e só precisa ser refeito se esse arquivo mudar:

```bash
bindgen /usr/include/sane/sane.h --allowlist-type 'SANE_.*' --allowlist-var 'SANE_.*' \
    --blocklist-type SANE_Auth_Data --no-prepend-enum-name \
    --default-macro-constant-type signed --rust-target 1.85 --rust-edition 2024 \
    --raw-line '// Como refazer este arquivo: veja "Bindings do SANE" no README.' \
    -o crates/sane-v39ii/src/sys.rs
```

O firmware e as capturas USB não entram no repositório: o firmware é da Epson, e as capturas podem conter o número de série.

## Licença

Copyright 2026 Michael Borges. Distribuído sob a [Apache License 2.0](LICENSE).

Este não é um produto oficial da Seiko Epson Corporation, nem é afiliado a ela ou endossado por ela. "Epson" e "Epson Perfection" são marcas dela, citadas só para identificar o scanner compatível.

As fontes em `crates/v39ii-gui/fonts` têm licenças próprias, guardadas na mesma pasta. O arquivo [NOTICE](NOTICE) reúne esses avisos.
