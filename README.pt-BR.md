[🇺🇸 English](README.md) · **🇧🇷 Português**

# Epson V39 II no Linux

Driver livre, em Rust, para o scanner **Epson Perfection V39 II** (GT-S660, USB `04b8:013f`), com janela própria.

![Janela do programa com uma prévia, o recorte e a lista de páginas](docs/imagens/janela.png)

*A janela com o scanner simulado, que mostra uma imagem de teste.*

- **Janela:** prévia, recorte, várias páginas, ajustes de imagem e texto pesquisável (OCR em português). Salva em PDF, PNG, JPEG e JPEG XL.
- **Outros programas:** funciona no simple-scan (Digitalizador de Documentos) e no `scanimage`.
- **Resolução:** cor e cinza, de 75 a 2400 dpi. A página inteira a 2400 dpi leva quase 7 minutos.
- **Botões do scanner:** PDF, E-mail, Copiar e Iniciar, com a janela aberta.

Testado em um V39 II real, no Ubuntu 26.04. Veja [o que está provado e o que ainda falta testar](docs/como-foi-feito.md#o-que-está-provado-e-o-que-não-está).

Projeto independente, sem vínculo com a Epson.

## Instalar

Para **Ubuntu 26.04, x86_64**.

1. **[Baixe o arquivo `.deb` da versão mais recente](https://github.com/michaelborges21/epson-v39ii/releases/latest)**.
2. Na pasta dele, rode:

   ```bash
   sudo apt install ./epson-v39ii_*_amd64.deb
   ```

3. Consiga o firmware, como explica a próxima seção.
4. Reconecte o cabo do scanner e abra **Epson V39 II** nos aplicativos.

Já usou os scripts `install-*.sh`? [Desfaça-os](#desinstalar-o-que-veio-dos-scripts) **antes** de instalar o pacote. Sem isso, o menu continua abrindo a janela antiga.

Para remover: `sudo apt purge epson-v39ii`.

### O firmware da Epson

O scanner precisa do arquivo `esfw0282.bin`, que é da Epson e **não vem no pacote**. Ele faz parte do [Epson Scan 2 para Linux](https://support.epson.net/linux/en/epsonscan2.php). **Não é preciso instalar o Epson Scan 2:** basta baixar o pacote dele.

1. Na página da Epson, baixe o pacote **deb de 64 bits** para `~/Downloads`. Não o instale.
2. Rode, sem `sudo`:

   ```bash
   v39ii-cli install-firmware
   ```

O comando tira só esse arquivo do pacote, confere se é o firmware testado e o guarda em `~/v39ii-firmware`. É uma vez só por usuário do computador. Se o pacote estiver em outra pasta, passe o caminho no fim do comando. Se o Epson Scan 2 já estiver instalado, o comando copia o arquivo dele, e depois você pode desinstalá-lo.

O firmware testado é o da versão 6.7.80.0. Se a Epson o mudar em outra versão, o comando recusa o arquivo e não grava nada.

O uso do arquivo segue a licença da Epson, que acompanha o pacote. Leia-a antes. Ela não permite distribuir o software a outras pessoas, e por isso cada um baixa o seu.

## Usar

### Pela janela

1. Escolha um **perfil** ou ajuste os campos. O botão ao lado guarda os ajustes no perfil.
2. **Prévia** (Ctrl+P) lê o vidro inteiro. Arraste sobre ela para desenhar o recorte, ou escolha um tamanho, como A4.
3. **Digitalizar** (Ctrl+Enter) acrescenta uma página à fila. Arraste as páginas para mudar a ordem, gire ou exclua cada uma.
4. **Salvar Documento** (Ctrl+S) grava direto em `~/Documentos/Digitalizações`. A seta ao lado tem **Salvar como…** e a troca de pasta.

Os formatos são PDF, PNG, JPEG e JPEG XL (só sem perdas). Os ajustes de imagem (brilho, contraste, gama, alinhamento e limpeza do fundo) valem para todas as páginas e não mexem no que já foi lido. A cor e a resolução ficam presas à página quando ela é digitalizada.

O texto pesquisável no PDF (OCR) usa o Tesseract. O pacote `.deb` já o traz; se ele faltar, a janela mostra como instalar.

**Botões do scanner**, com a janela aberta (também minimizada), da esquerda para a direita:

- **PDF:** digitaliza com os ajustes da tela e salva um PDF só com essa página na pasta de destino.
- **E-mail:** faz o mesmo e abre uma mensagem com o PDF anexado. Alguns programas e o e-mail no navegador ignoram o anexo; nesse caso, arraste o arquivo da pasta.
- **Copiar:** imprime a página na impressora padrão do sistema, sem deixar arquivo. Só reduz o que não cabe na folha. Sem impressora instalada, avisa e não digitaliza.
- **Iniciar:** faz o mesmo que **Digitalizar**.

Ao abrir a janela com o scanner recém-ligado, espere uns 10 segundos: os botões só respondem depois do firmware. Se eles pararem de responder, reconecte o cabo.

Ctrl com a roda do mouse aproxima a imagem. Ctrl + e Ctrl − mudam o tamanho da interface.

Ao cancelar ou fechar no meio, a janela espera o scanner terminar a página, para o carro voltar à origem.

### Em outros programas

```bash
scanimage -L
```

A lista deve mostrar `Epson Perfection V39 II`. Para digitalizar, use o simple-scan ou, trocando o nome pelo que apareceu na lista:

```bash
scanimage -d v39ii:usb:001:015 --mode Color --resolution 300 --format=png -o digitalizacao.png
```

Ao cancelar, o scanner termina a página antes de aceitar outra.

### Pela linha de comando

Feche o Epson Scan 2 e o simple-scan, ponha a folha no vidro e rode, sem `sudo`:

```bash
v39ii-cli scan                          # página inteira, cor, 300 dpi
v39ii-cli scan --mode gray --dpi 150 -o folha.png
v39ii-cli scan --height 15              # só uma faixa de 15 mm
v39ii-cli list                          # mostra os scanners conectados
v39ii-cli descriptors                   # abre o scanner e mostra os endpoints
```

Com `-v`, ele mostra o passo a passo. O firmware é enviado sozinho quando falta; para usar um arquivo em outra pasta, passe `--firmware caminho`. Com `--readings pasta`, o `scan` guarda os dados crus da calibração, para diagnóstico.

O Ctrl+C descarta a imagem, mas o scanner termina a página. Um segundo Ctrl+C sai na hora e exige reconectar o cabo.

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

## Para quem desenvolve

Quer saber como o driver nasceu, ou fazer o mesmo com outro scanner? Leia [Como se fez e como se faz](docs/como-foi-feito.md). O protocolo está em [docs/protocolo.md](docs/protocolo.md).

**Está aprendendo Rust?** Comece pelo [guia do código](docs/guia-do-codigo.md): onde está o `main.rs`, o que faz cada pasta e cada arquivo, e exercícios que não precisam do scanner.

### Compilar e testar

Exige Rust 1.93 ou mais novo. Os testes não precisam do scanner.

```bash
cargo build --release
cargo test
V39II_SIMULATE=1 ./target/release/v39ii-gui     # janela, sem o scanner
```

Na janela com o scanner simulado, F1 a F4 fazem o papel dos quatro botões.

O scanner simulado também aparece nos outros programas, com o backend SANE instalado:

```bash
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o teste.png
V39II_SIMULATE=1 simple-scan
```

A imagem tem barras coloridas em cima, um degradê embaixo e um quadrado preto no canto superior esquerdo.

### Instalar sem o pacote

Para desenvolver, os scripts instalam direto do código compilado. Não os use junto com o pacote: os dois gravam o backend SANE no mesmo lugar.

```bash
sudo apt install cargo acl sane-utils
cargo build --release
./packaging/install-udev.sh
./packaging/install-sane.sh
./packaging/install-gui.sh       # não pede sudo; põe a janela nos aplicativos
```

Os outros scripts pedem `sudo` só para copiar arquivos e recarregar a regra udev. A regra libera o scanner para quem está com a sessão aberta no computador e para o grupo `scanner`.

### Gerar o pacote

```bash
sudo apt install cargo dpkg-dev
cargo install cargo-deb --locked
./packaging/build-deb.sh         # o arquivo sai em target/debian
```

A receita fica em `crates/v39ii-gui/Cargo.toml`, em `[package.metadata.deb]`. A versão vem do `Cargo.toml` da raiz.

### Desinstalar o que veio dos scripts

Na pasta do repositório:

```bash
./packaging/uninstall-gui.sh
./packaging/uninstall-sane.sh
sudo rm -f /etc/udev/rules.d/65-epson-v39ii.rules
```

Faça isso antes de instalar o pacote: depois, o `uninstall-sane.sh` apaga a biblioteca dele.

### Descritores esperados

| Campo | Valor |
|---|---|
| ID USB | `04b8:013f` |
| Classe | `ff/ff/ff` |
| Interface | 0, alternate setting 0 |
| Bulk IN | `0x81`, 512 bytes |
| Bulk OUT | `0x02`, 512 bytes |

Não há endpoint de interrupção.

### Organização

O [guia do código](docs/guia-do-codigo.md) explica cada arquivo. Em resumo:

- `crates/v39ii-core`: acesso USB e erros, sem depender da linha de comando nem do SANE.
- `crates/v39ii-cli`: o programa `v39ii-cli`.
- `crates/v39ii-gui`: a janela de digitalização.
- `crates/sane-v39ii`: a biblioteca `libsane-v39ii.so.1`, que o SANE carrega.
- `packaging`: a regra udev, o registro no SANE, os scripts de instalação e o do pacote `.deb`.

#### Bindings do SANE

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
