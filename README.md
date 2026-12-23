# epson-v39ii

Driver em Rust, no espaço do usuário, para o scanner Epson Perfection V39 II (GT-S660) no Linux.

**Estado:** marco 3, em teste. A linha de comando envia o firmware e digitaliza uma faixa de 15 mm em cinza, a 300 dpi. No `scanimage` e no simple-scan (Digitalizador de Documentos) o scanner aparece, mas ainda não digitaliza; um modo simulado gera uma imagem de teste.

## Instalar

No Ubuntu 26.04:

```bash
sudo apt install cargo acl sane-utils
cargo build --release
./packaging/install-udev.sh
./packaging/install-sane.sh
```

Os scripts pedem `sudo` só para copiar arquivos e recarregar a regra udev. A regra libera o scanner para quem está com a sessão aberta no computador e para o grupo `scanner`.

## Usar

Sem `sudo`:

```bash
./target/release/v39ii-cli list
./target/release/v39ii-cli descriptors
```

- `list` mostra os scanners conectados. Funciona mesmo sem a regra udev.
- `descriptors` abre o scanner, reserva a interface 0 e mostra os endpoints.
- `-v` mostra o passo a passo.

### Primeira imagem

Feche o Epson Scan 2 e o simple-scan. Ponha uma folha sem dados pessoais encostada no topo do vidro, no lado da origem, e feche a tampa.

```bash
./target/release/v39ii-cli firmware   # só envia o firmware e espera o "pronto"
./target/release/v39ii-cli scan       # move o carro e digitaliza a faixa
```

O `scan` cria `primeira-imagem.png` (2480 x 177 pixels) e a pasta `v39ii-leituras`, com os dados crus do sensor usados para acertar a calibração. A imagem sai mais escura que a da Epson: a curva de tons ainda não foi medida.

O firmware `esfw0282.bin` é procurado em `~/v39ii-firmware` e em `/usr/share/epsonscan2`. Outro lugar: `--firmware caminho`.

**Se o scanner travar:** o driver para de enviar comandos no primeiro erro. Tire o cabo USB, espere 10 segundos e reconecte. Evite Ctrl+C durante o `scan`, porque ainda não sabemos cancelar no meio.

A correção de luz embutida foi calculada para o scanner da gravação. Em outro V39 II, a imagem pode sair com listras.

O número de série do scanner não aparece em nenhuma saída.

### Nos programas de digitalização

```bash
scanimage -L
```

A lista deve mostrar `Epson Perfection V39 II`. Ao mandar digitalizar, o programa avisa que a operação não é suportada: por enquanto, só o `v39ii-cli scan` digitaliza.

Para ver o caminho inteiro funcionar, ligue o scanner simulado. Ele não usa o USB:

```bash
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o teste.png
V39II_SIMULATE=1 simple-scan
```

A imagem tem barras coloridas em cima, um degradê embaixo e um quadrado preto no canto superior esquerdo.

### Desinstalar

```bash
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
| `sem permissão para abrir ...` | Rode `./packaging/install-udev.sh` e reconecte o cabo. Por SSH, entre no grupo `scanner`. |
| `o scanner está em uso por outro programa` | Feche o Epson Scan 2, o simple-scan ou outro programa de digitalização. |
| `scanimage -L` não mostra o V39 II | Rode `SANE_DEBUG_DLL=3 scanimage -L 2>&1 \| grep v39ii` e veja se a biblioteca foi carregada. |
| `Operation not supported` ao digitalizar | É o esperado neste marco. Use `v39ii-cli scan`. |
| `resposta inesperada` ou `tempo esgotado` | Tire o cabo USB, espere 10 segundos e reconecte. A mensagem diz em que comando parou. |

O SANE só repassa um código de erro. Para ver a mensagem completa do driver, use `SANE_DEBUG_V39II=1` (até `4` para mais detalhes).

Para conferir a permissão, use `getfacl` no caminho que o `list` mostra. Seu usuário deve aparecer com `rw-`.

## Organização

- `crates/v39ii-core`: acesso USB e erros, sem depender da linha de comando nem do SANE.
- `crates/v39ii-cli`: o programa `v39ii-cli`.
- `crates/sane-v39ii`: a biblioteca `libsane-v39ii.so.1`, que o SANE carrega.
- `packaging`: a regra udev, o registro no SANE e os scripts de instalação.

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
