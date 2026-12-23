# Protocolo do cabo

Lido na gravação do Epson Scan 2 6.7.80.0 com um V39 II real, em 2026-12-23. Os roteiros completos de 300 dpi, em cinza e em cor, e de 600 dpi em cor estão em `crates/v39ii-core/recipes`, com o horário de cada comando.

- **[C]** comprovado: está na gravação.
- **[D]** deduzido: a conta fecha com a gravação, mas a interpretação é nossa.

O código foi conferido byte a byte contra a gravação e, em 2026-12-23, digitalizou a faixa de 300 dpi em cinza no scanner real. Depois, digitalizou a página inteira em cor, com a calibração própria.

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

As leituras de memória do passo 3 usam o tipo `0B`: 16 bytes em `0x00040000` e depois blocos de 64 KiB. Em cinza, os quatro vêm de `0x00320000`. Em cor, são 17 em 300 dpi, entre `0x00040000` e `0x00070000`, e 20 em 600, entre `0x00070000` e `0x000D0000`, fora de ordem.

As cinco digitalizações foram gravadas sem religar o scanner, então uma resposta igual nas cinco ainda pode mudar entre uma ligação e outra. Foi o caso de `1E 87`: `01 00 F4 FF E8 FF` na gravação e `01 00 F8 FF E7 FF` no primeiro teste do driver. Parecem ser -12 e -24, depois -8 e -25 [D]. Não sabemos o que medem nem se o Epson Scan 2 muda algum comando por causa delas.

No roteiro, `<~` marca as respostas que podem variar: o contador (`1E E4` com `05`), a chave da calibração, `1E 87`, `1E 92`, `1E 08`, o primeiro `1B 25` e o cabeçalho em `0x00040000`. O driver confere o tamanho delas, salva o valor e avisa se mudou. As outras precisam ser iguais, inclusive o modelo e o `1B 25` que antecede o movimento até o topo da área.

## Valores por modo

| | 300 cor | 300 cinza | 600 cor | |
|---|---|---|---|---|
| Pixels crus por linha | 2592 | 2592 | 5184 | [C] |
| Linhas por polegada | 400 | 1200 | 600 | [C] |
| Linhas por bloco | 33 | 101 | 16 | [C] |

- Linhas por bloco = parte inteira de `262144 / bytes por linha`. Cada bloco termina com 8 bytes de significado desconhecido. [D]
- Passos durante a imagem = linhas x 1200 / linhas por polegada. Conferido com 15 e 115 mm de altura. [D]
- Passos até o topo = topo em 1/1200 de polegada + 63. Conferido em 0 e em 100 mm. [D]

## Formato da linha em 300 dpi cinza [C]

- Bytes pares são a metade esquerda e ímpares a direita, com 1296 pixels cada.
- A metade direita chega girada em 216 pixels.
- A imagem começa no pixel 16. Quatro linhas cruas viram uma.
- Os tons são mais escuros que os do PNG da Epson. O driver aplica `saida = 255 * (cru / 255) ** (1 / 1.25)`, ajuste feito em uma única linha, com erro médio de 3 níveis. [D]

Em cor, o formato é o mesmo, com três planos por linha: vermelho, verde e azul [D]. Uma capa de livro com verde, vermelho, azul e amarelo saiu com as cores certas. O scanner manda 400 linhas por polegada, e o driver reduz para 300 pela média.

As cores são lidas uma depois da outra, com o carro em movimento, e saem desencontradas. Medimos 0,22 linha de 300 dpi entre cada par, perto de 1/3 de linha crua (0,25). O driver compensa 1/3 de linha crua. Nos PNGs da Epson o desencontro é zero. [D] No scanner real, a mesma capa de livro ficou com menos desencontro depois da correção. A medida veio de um PDF, e o JPEG dele esconde parte do efeito: falta repetir em PNG.

Em objetos afastados do vidro, como o fundo em volta de um livro com a tampa aberta, aparecem listras verticais fracas a cada 3,56 pixels (0,3 mm). Elas não dependem do nível escuro nem de pixel par ou ímpar. O mais provável é que venham da fileira de lentes do sensor, fora de foco. [D]

## 600 dpi

- **Linha:** as metades têm 2592 pixels, a direita chega girada em 432 e a imagem começa no pixel 32. [D] Prova do giro: montadas assim, as tabelas de correção de 300 e de 600 dpi coincidem pixel a pixel, com correlação de 0,995 nas três cores; com qualquer outro giro, fica abaixo de 0,93.
- **Fim da varredura:** a gravação parou um bloco antes do fim. O driver encerra com `1B 40`, como nas quatro digitalizações de 300 dpi. [D]
- **Cinza:** não foi gravado. O driver lê em cor, com os comandos gravados, e converte no computador com os pesos 0,299, 0,587 e 0,114.
- **Área:** só 10 mm a partir do topo foram gravados. Altura e topo maiores usam as contas acima, que valeram em 300 dpi. [D]
- **Ainda sem teste no scanner real.** A página em cor tem 107 MB.

## Calibração [D]

Conta deduzida das leituras do scanner real e da tabela que a Epson calculou para ele em 300 dpi cinza. O driver a usa em cinza e em cor.

As leituras do sensor são u16. `escuro` é a média das 32 linhas da leitura escura (linha 163 do roteiro). `branco` é a média da metade mais clara das 192 linhas da passada branca (linha 213). Um valor por pixel, na ordem crua do cabo:

```python
preto = [escuro[0::2].min(), escuro[1::2].min()]   # um nível por metade do sensor
baixo = (escuro - preto_da_metade) // 16
luz   = branco - escuro
ref   = luz.min()                                  # um nível por cor
alto  = (luz - ref) // 64
tabela = alto * 256 + baixo                        # u16, enviada com 1E 84
```

O `1E 42` da imagem leva `ref` das três cores e depois os dois níveis de preto, repetidos para cada cor.

O que sustenta a conta:

- `baixo` acompanha o escuro com correlação de 0,995 e 0,999 (uma por metade), e inclinação de 1/16.
- `alto` acompanha a luz com 0,996 e 0,994, e inclinação de 1/64.
- Nas cinco tabelas gravadas, o menor valor de cada parte é 0, como a subtração do mínimo exige.
- Recalculada com as leituras novas, a tabela cabe em 8 bits por parte (máximos 247 e 212; na da Epson, 250 e 214).

O que não fecha:

- `ref` deu 37.425, e a Epson usou 37.977, 1,5% a mais. As leituras são de outra ligação do scanner, então pode ser variação da luz ou outra forma de resumir as linhas.
- Numa folha branca, a nossa tabela deixaria listras um pouco maiores que a da Epson: desvio de 0,58 contra 0,43 níveis em 240. Com a média de todas as linhas seriam 0,69; a metade mais clara talvez ganhe por ignorar poeira.
- Não sabemos para que servem as duas passadas extras nem as leituras de memória em `0x00320000`, que vieram idênticas nas quatro vezes. A conta acima não precisa delas.
- Em cor, a conta foi conferida com leituras reais: o ganho de cada cor acompanha o da tabela da Epson com correlação de 0,994 a 0,996, mais do que com o das outras cores. Isso confirma os três planos em sequência. A 600 dpi faltam as leituras.

## O que falta

- **Página inteira:** as contas acima vêm de gravações até 216 mm do topo. A extrapolação até 297 mm funcionou no scanner real.
- **Cancelar, erros, 1200 a 4800 dpi e cinza a 600:** ainda sem captura. A segunda rodada de gravação cobre tudo, menos os erros. Sem o comando de cancelar, o driver lê o resto da página e descarta. No scanner real isso funcionou pelo simple-scan, e a varredura seguinte saiu completa.
