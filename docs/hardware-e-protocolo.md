# Hardware e protocolo do V39 II

Situação em 2026-12-23. O que já se sabe do protocolo do cabo está em [protocolo.md](protocolo.md). O código aberto do Epson Scan 2 identifica o modelo, mas quem conversa com o scanner é o plugin fechado `es2intif`.

## USB, confirmado no aparelho real

| Campo | Valor |
|---|---|
| ID | `04b8:013f` (o V39 antigo é `04b8:013d`) |
| Velocidade | USB 2.0 High Speed |
| bcdDevice | 1.00 |
| Classe | `ff/ff/ff`, específica do fabricante |
| Configuração | 1, até 500 mA pelo barramento |
| Interface | 0, alternate setting 0 |
| Bulk IN | `0x81`, 512 bytes |
| Bulk OUT | `0x02`, 512 bytes |

Não há endpoint de interrupção. O estado dos 4 botões deve ser consultado por comando, o que ainda não foi confirmado.

## Correções à ficha técnica original

O projeto começou com uma ficha que tem erros. Se ela reaparecer, valem estes dados:

| Item | A ficha diz | O correto |
|---|---|---|
| Protocolo | ESC/I-2 | ESC/I clássico, e só entre o Epson Scan 2 e o plugin |
| Firmware | similar ao `esfw010c.bin` | `esfw0282.bin` |
| Botões | interrupção USB | não existe esse endpoint |
| 12.800 dpi | resolução do aparelho | interpolação no computador; o scanner recebe no máximo 4800 |
| Regra udev | prefixo `99-` e `MODE="0666"` | prefixo entre 60 e 73, com `uaccess` e sem `0666` |

## Epson Scan 2, lido no código aberto

Fonte: [espelho não oficial da versão 6.7.63.0](https://github.com/mfeldheim/epsonscan2/tree/301c366f73a4bd648c07cce9c8730ee92f2bef92). Versões mais novas não foram comparadas.

- O modelo interno é `ES0283` ([ES0283.json](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/Resources/Models/ES0283/WW/ES0283.json)).
- O núcleo executa o `es2intif`, lê a porta TCP que ele imprime e conecta em localhost ([ipcInterfaceImpl.cpp](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/src/ES2Command/Src/Interface/ipc/ipcInterfaceImpl.cpp#L218-L298)).
- Os comandos ESC/I dessa conversa estão em [ESCICommand.h](https://github.com/mfeldheim/epsonscan2/blob/301c366f73a4bd648c07cce9c8730ee92f2bef92/src/ES2Command/Src/Command/ESCI/ESCICommand.h#L53-L88). **Não os envie direto ao scanner.**
- Resoluções pedidas ao plugin: 300, 600, 1200, 2400 e 4800 dpi. Em cores, até 300 dpi, a tabela vertical pede 400; o motivo não está documentado.
- No Linux, ele não consulta os botões do V39 II.

## Firmware

O scanner precisa receber o firmware a cada ligação, como a gravação mostrou. O envio está em [protocolo.md](protocolo.md). O arquivo `esfw0282.bin` vem no pacote oficial da Epson. O dono do scanner o extrai na própria máquina, e ele nunca entra no repositório.

## O que falta descobrir

A primeira captura cobre o envio do firmware, 300 dpi em cor (duas vezes) e em cinza, 300 dpi com o topo em 10 cm e 600 dpi em cor. A segunda cobre 1200 e 2400 dpi, cinza a 600 e 1200 e o cancelamento. Os botões ficam para um teste à parte.

| Lacuna | Captura necessária |
|---|---|
| Resposta de erro do scanner | Ainda não vista em nenhuma captura |
| 4800 dpi | O Epson Scan 2 recusou 210 mm de largura. Tentar uma área mais estreita |
| Botões | Confirmar `1E 85` no scanner real com `v39ii-cli buttons` (veja abaixo). Em 2026-12-24, `1B 03`, `1E 65`, `1E 9F` e `1E 53` não mudaram com nenhum botão |

## Pista do V39 antigo

O projeto [makkara/epson-v39](https://github.com/makkara/epson-v39) (GPL-2+) documenta o V39 antigo. O autor relata que os dois firmwares usam os mesmos comandos USB, mais um novo, com sensor e circuito analógico diferentes. Nada disso foi testado no V39 II.

Parte dessa documentação veio da análise de binários da Epson. Em 2026-12-25, o dono autorizou consultá-la para achar o comando dos botões. Outros usos dependem de nova autorização.

**Botões [hipótese]:** segundo o [PROTOCOL.md](https://github.com/makkara/epson-v39/blob/master/PROTOCOL.md), a consulta `1E 85` devolve um byte: `00` nenhum, `01` Start, `02` Copy, `03` E-mail e `04` PDF. O scanner guarda o último toque até a leitura seguinte. O autor confirmou no V39 antigo; falta confirmar no V39 II. O driver encerra a conversa se vier outra resposta.
