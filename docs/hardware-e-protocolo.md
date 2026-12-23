# Hardware e protocolo do V39 II

Situação em 2026-12-23. **O protocolo que passa no cabo ainda não foi decifrado.** A primeira captura USB já foi feita e está em análise. O código aberto do Epson Scan 2 identifica o modelo, mas quem conversa com o scanner é o plugin fechado `es2intif`.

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

Pelo que se sabe do modelo, o scanner precisa receber o firmware a cada ligação. Não há rotina de envio no código aberto, então o envio deve ocorrer no plugin. O arquivo `esfw0282.bin` vem no pacote oficial da Epson. O dono do scanner o extrai na própria máquina, e ele nunca entra no repositório.

Um [log público de um V39 II real](https://github.com/daniel-tameling/HowToEpsonV39IILinux) mostra cerca de 8 segundos na primeira identificação. Isso combina com a partida do firmware, mas é inferência.

## O que falta descobrir

A primeira captura cobre o envio do firmware, 300 dpi em cor (duas vezes) e em cinza, 300 dpi com o topo em 10 cm e 600 dpi em cor. Falta uma segunda rodada, com 1200 a 4800 dpi e cancelamento. Os botões ficam para um teste à parte.

| Lacuna | Captura necessária |
|---|---|
| Envio do firmware e sinal de pronto | Da conexão do cabo até o Epson Scan 2 abrir |
| Como saber que o firmware já está carregado | Segunda abertura, sem desplugar |
| Formato de comando, resposta e erro | As duas capturas acima |
| Calibração, blocos de imagem e ordem das cores | Área pequena a 300 dpi, em cor e em cinza |
| Parâmetros por resolução | A mesma área a 600 e 1200 dpi (2400 e 4800 depois) |
| Posição e motor | 300 dpi com o topo em 0, 5 e 15 cm |
| Cache de calibração | Duas varreduras iguais seguidas |
| Cancelamento | Cancelar no meio de uma varredura a 600 dpi |
| Botões (fase 2) | Driver da Epson no Windows, ou teste direto depois de conhecer o protocolo |

## Pista ainda não autorizada

O projeto [makkara/epson-v39](https://github.com/makkara/epson-v39) (GPL-2+) documenta o V39 antigo. O autor relata que os dois firmwares usam os mesmos comandos USB, mais um novo, com sensor e circuito analógico diferentes. Nada disso foi testado no V39 II.

Parte dessa documentação veio da análise de binários da Epson, e o uso dela depende do dono do projeto. Por isso, os bytes não estão reproduzidos aqui. Se ele aceitar, trate tudo como hipótese a confirmar nas capturas.
