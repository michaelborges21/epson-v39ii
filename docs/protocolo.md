# Protocolo do cabo

Lido na gravação do Epson Scan 2 6.7.80.0 com um V39 II real, em 2026-12-23. O roteiro completo de 300 dpi em cinza está em `crates/v39ii-core/recipes/cinza300.txt`, com o horário de cada comando.

- **[C]** comprovado: está na gravação.
- **[D]** deduzido: a conta fecha com a gravação, mas a interpretação é nossa.

O código foi conferido byte a byte contra a gravação. Falta conferir no scanner real.

## Transporte [C]

Bulk OUT `0x02` e bulk IN `0x81`, com inteiros em little-endian. `06` é o "ok" do scanner. Cada comando tem 2 bytes e segue uma destas formas:

| Forma | Troca | Comandos |
|---|---|---|
| Pergunta | opcode, resposta | `1B 03`, `1B 13`, `1E 47`, `1E 53`, `1E 65`, `1E 92`, `1E 9F` |
| Ação | opcode, `06` | `1B 40`, `1E 05` |
| Ajuste | opcode, `06`, parâmetros, `06` | os demais |
| Consulta com parâmetro | opcode, `06`, parâmetros, resposta | `1E 83`, `1B 25`, `1E 87`, `1E 08` |
| `1E E4` | opcode, `06`, parâmetros, `06`, resposta | só ele |
| Escrever na memória, `1E 84` | opcode, `06`, cabeçalho, dados, `06` | só ele |

Cabeçalho de `1E 83` e `1E 84`: tipo u8, `00`, endereço u32, tamanho u32.

## Estado: `1B 03` [C]

| Resposta | Quando apareceu |
|---|---|
| `08 00` | sem firmware |
| `1A 00`, `5A 00` | iniciando depois do firmware |
| `18 00` | pronto |
| `58 00` | ocupado |

O driver espera `18 00` antes de seguir e trata qualquer outro valor como erro.

## Firmware [C]

`esfw0282.bin`: 65.793 bytes, SHA-256 `a5b7116dc25f49962354261f7504f944d855723eff954b9d16ab2796e8c9eb64`. É da Epson e não entra no repositório.

```
> 1B 06            < 06
> arquivo[0x4C..0x50]
> arquivo[0x100..0x10100]     (65.536 bytes, numa escrita só)
> soma desses bytes, módulo 256
                   < 06
> 1B 16            < 06
> 80               < 06
```

A consulta seguinte demorou 2,7 s, e o pronto veio 9 s depois do envio. Se o estado inicial já for `18 00`, não há envio.

## Digitalização

A ordem está no roteiro. Em resumo [C]:

1. Três curvas identidade na memória e identificação (`1B 13`).
2. Ajuste do sensor (`1E 31`) e dos LEDs (`1E 22`), com leituras curtas.
3. Leitura escura, duas passadas com outros LEDs, 4 leituras de memória e passada branca.
4. Tabela de correção: `1E 84`, tipo `06`, em `0x02012000`.
5. Posição (`1E 01` e `1E 05`), parâmetros da imagem e leitura (`1E 47`).
6. `1B 40` ao fim. O "ok" demora 1,2 s; provavelmente é o carro voltando [D].

As leituras de memória do passo 3 usam o tipo `0B`: 16 bytes em `0x00040000` e depois blocos de 64 KiB. Em cinza, os quatro vêm de `0x00320000`. Em 300 dpi cor, são 17, entre `0x00040000` e `0x00070000`, fora de ordem.

As cinco digitalizações foram gravadas sem religar o scanner, então uma resposta igual nas cinco ainda pode mudar entre uma ligação e outra. Foi o caso de `1E 87`: `01 00 F4 FF E8 FF` na gravação e `01 00 F8 FF E7 FF` no primeiro teste do driver. Parecem ser -12 e -24, depois -8 e -25 [D]. Não sabemos o que medem nem se o Epson Scan 2 muda algum comando por causa delas.

No roteiro, `<~` marca as respostas que podem variar: o contador (`1E E4` com `05`), a chave da calibração, `1E 87`, `1E 92`, `1E 08`, o primeiro `1B 25` e o cabeçalho em `0x00040000`. O driver confere o tamanho delas, salva o valor e avisa se mudou. As outras precisam ser iguais, inclusive o modelo e o `1B 25` que antecede o movimento até o topo da área.

## Valores por modo

| | 300 cor | 300 cinza | 600 cor | |
|---|---|---|---|---|
| Pixels crus por linha | 2592 | 2592 | 5184 | [C] |
| Linhas por polegada | 400 | 1200 | 600 | [C] |
| Linhas por bloco | 33 | 101 | 16 | [C] |

- Linhas por bloco = parte inteira de `262144 / bytes por linha`. Cada bloco termina com 8 bytes de significado desconhecido. [D]
- Passos até o topo = topo em 1/1200 de polegada + 63. Conferido em 0 e em 100 mm. [D]

## Formato da linha em 300 dpi cinza [C]

- Bytes pares são a metade esquerda e ímpares a direita, com 1296 pixels cada.
- A metade direita chega girada em 216 pixels.
- A imagem começa no pixel 16. Quatro linhas cruas viram uma.
- Os tons são mais escuros que os do PNG da Epson, que aplica uma curva ainda não medida.

## O que falta

- **Calibração:** a gravação perdeu o conteúdo das leituras do sensor. O `v39ii-cli scan` as salva em `v39ii-leituras`, com nomes `LINHA-COMANDO-BLOCO.bin`, em que a linha é a do roteiro. Até lá, a tabela de correção é a que a Epson calculou para o scanner da gravação.
- **Página inteira:** o roteiro cobre 15 mm. Outras alturas dependem das fórmulas [D].
- **Cancelar, erros, 1200 a 4800 dpi e cinza a 600:** ainda sem captura.
