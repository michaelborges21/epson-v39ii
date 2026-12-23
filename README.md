# epson-v39ii

Driver em Rust, no espaço do usuário, para o scanner Epson Perfection V39 II (GT-S660) no Linux.

**Estado:** marco 1. O programa encontra o scanner, mostra os descritores USB e reserva a interface. Ele ainda não digitaliza e não envia nenhum comando ao aparelho.

## Instalar

No Ubuntu 26.04:

```bash
sudo apt install cargo acl
cargo build --release
./packaging/install-udev.sh
```

O script pede `sudo` só para copiar a regra udev e recarregá-la. A regra libera o scanner para quem está com a sessão aberta no computador e para o grupo `scanner`.

## Usar

Sem `sudo`:

```bash
./target/release/v39ii-cli list
./target/release/v39ii-cli descriptors
```

- `list` mostra os scanners conectados. Funciona mesmo sem a regra udev.
- `descriptors` abre o scanner, reserva a interface 0 e mostra os endpoints.
- `-v` mostra o passo a passo.

O número de série do scanner não aparece em nenhuma saída.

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

Para conferir a permissão, use `getfacl` no caminho que o `list` mostra. Seu usuário deve aparecer com `rw-`.

## Organização

- `crates/v39ii-core`: acesso USB e erros, sem depender da linha de comando nem do SANE.
- `crates/v39ii-cli`: o programa `v39ii-cli`.
- `packaging`: a regra udev e o script que a instala.

O firmware e as capturas USB não entram no repositório: o firmware é da Epson, e as capturas podem conter o número de série.
