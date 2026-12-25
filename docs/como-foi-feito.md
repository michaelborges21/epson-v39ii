[🇺🇸 English](how-it-was-made.md) · **🇧🇷 Português**

# Como se fez e como se faz: um driver para um scanner de firmware fechado

O Epson Perfection V39 II (GT-S660) não tinha driver livre que conhecêssemos. No Linux, ele depende do Epson Scan 2, e quem conversa com o scanner ali é um plugin de código fechado. Este documento conta como nasceu um driver próprio, em Rust, e como repetir o caminho com outro aparelho.

- **[Parte 1: como se fez](#parte-1-como-se-fez).** A história, as técnicas, a arquitetura e os becos sem saída.
- **[Parte 2: como se faz](#parte-2-como-se-faz).** Um guia para outro scanner.
- **[O que está provado e o que não está](#o-que-está-provado-e-o-que-não-está).** Para quem quer confiar, ou desconfiar, com critério.

Os valores exatos do protocolo ficam em [protocolo.md](protocolo.md). Para instalar e usar o driver, veja o [README](../README.pt-BR.md).

> Este projeto é independente, sem vínculo com a Epson. O firmware do scanner é dela, não está neste repositório e não é reproduzido aqui.

**Quem fez.** Michael Borges é o desenvolvedor Rust e o arquiteto do projeto: definiu o objetivo, tomou as decisões técnicas, operou e testou o scanner e aprovou cada etapa. O Claude, a IA da Anthropic, foi o copiloto de código: o código, a análise das gravações e os documentos foram feitos com a ajuda dele, e o histórico do Git registra os commits de cada um. O "nós" do texto são os dois.

---

# Parte 1: como se fez

## O resumo em um minuto

1. Ligamos o scanner e lemos como ele se apresenta no USB.
2. Gravamos a conversa entre o programa da Epson e o scanner.
3. Separamos, nessa conversa, o que é fixo do que muda com o pedido.
4. Escrevemos um programa que repete a conversa e para na primeira resposta estranha.
5. Trocamos, aos poucos, os valores gravados por valores calculados.
6. Em volta disso, montamos o que uma pessoa usa: linha de comando, SANE, janela e botões.

Não abrimos nem descompilamos o plugin da Epson. O método foi observar de fora: o que entra, o que sai, e que conta liga um ao outro.

## Três palavras para acompanhar

- **Firmware:** o programa que roda dentro do scanner. O V39 II não o guarda: o computador precisa enviá-lo sempre que o aparelho é ligado.
- **Protocolo:** a língua falada no cabo. Quais bytes o computador manda, em que ordem, e o que o scanner responde.
- **SANE:** o sistema que os programas de digitalização do Linux usam para achar scanners. Um *backend* é o tradutor de um modelo específico.

## Linha do tempo

Horário de Brasília. Os commits e outros documentos do repositório às vezes usam UTC, três horas à frente, e por isso marcam 25 de dezembro em fatos da noite do dia 24.

| Quando | O que aconteceu | Registro |
|---|---|---|
| 23/12, tarde | O programa encontra o scanner real, sem `sudo` | PR 1 |
| 23/12, tarde | O scanner aparece no `scanimage` e no simple-scan, mas ainda não digitaliza | PR 3 |
| 23/12, 17h | Primeira gravação do USB analisada. O driver envia o firmware e tira a primeira imagem: 15 mm de uma folha em branco | PR 4 |
| 23/12, 18h | Página inteira em cor a 300 dpi, também pelo simple-scan | PR 5 |
| 24/12, 18h | Páginas inteiras a 600, 1200 e 2400 dpi, com um susto no meio | PR 6 |
| 24/12, noite | Janela própria aprovada, depois de refeita para seguir o desenho do Michael. Os quatro botões da frente respondem | PRs 7 e 8 |
| 24/12, 22h | Licença, impressão, pacote `.deb`, ajuste de gama e páginas grandes com menos memória | PRs 9 a 12 |

Do primeiro commit ao último desses PRs passaram-se menos de 32 horas, com pausas. A velocidade veio de testes curtos: cada dúvida virava um comando, e o scanner real respondia.

## As decisões que moldaram o projeto

| Decisão | Por quê | O que custou |
|---|---|---|
| Rodar no espaço do usuário, sem módulo de kernel | O Linux já deixa um programa comum falar com um aparelho USB. Um erro derruba o programa, não o sistema | Uma regra de permissão (udev) para instalar |
| Instalar o programa da Epson só para gravar | Era a única fonte do protocolo do V39 II | Ter um programa fechado na máquina por um tempo |
| Não inventar comando | Um byte errado pode mover o motor na hora errada | Algumas funções ficaram de fora, como 4800 dpi |
| Um marco por vez, com aprovação | Erros aparecem cedo e baratos | Mais rodadas de teste com a pessoa na frente do scanner |
| Tudo em Rust | Escolha do Michael. O mesmo núcleo serve à linha de comando, ao SANE e à janela | Os dois scripts de gravação saíram em Python, antes dessa preferência |
| Licença Apache 2.0 | Permite o uso amplo, com autoria | Nada de código ou dependência só GPL ou AGPL |

## De onde veio cada descoberta

| Fonte | O que ela deu |
|---|---|
| Descritores USB do próprio scanner | Identificação, canais de comunicação, ausência de canal de interrupção |
| Gravação do USB com o Epson Scan 2 | Envio do firmware, ordem e formato dos comandos, valores de cada resolução, fim da varredura, cancelamento |
| Código aberto do Epson Scan 2, lido em um [espelho não oficial](https://github.com/mfeldheim/epsonscan2) | Nome interno do modelo, resoluções pedidas, o papel do plugin fechado e a informação de que, no Linux, ele não consulta os botões |
| Leituras feitas pelo nosso driver | A conta da correção de luz e as medidas que mudam a cada ligação |
| Documentação do V39 antigo, em [makkara/epson-v39](https://github.com/makkara/epson-v39) | O comando dos botões, `1E 85`. Na análise da primeira gravação, também serviu de comparação e de fonte de hipóteses, inclusive sobre o formato da tabela de correção de luz |

Sobre a última linha: o projeto do V39 antigo é GPL, e parte da documentação dele nasceu da análise de binários da Epson, feita pelo autor. Não copiamos código. Tratamos tudo que veio de lá como hipótese até o V39 II confirmar. A fórmula da correção de luz descrita lá não foi usada: a nossa foi deduzida das leituras.

## As técnicas, uma por uma

### 1. Deixar o aparelho se apresentar

Todo aparelho USB descreve a si mesmo ao ser ligado:

```bash
lsusb -d 04b8:013f                    # confirma que está ligado
sudo lsusb -v -d 04b8:013f            # mostra os descritores
```

A segunda saída traz o número de série na linha `iSerial`. Apague-o antes de colar em qualquer lugar.

O que ela disse:

- Classe `ff/ff/ff`, "específica do fabricante". Não há protocolo padrão para aproveitar.
- Um canal *bulk* de entrada (`0x81`) e um de saída (`0x02`), de 512 bytes. Toda a conversa passa por eles.
- Nenhum canal de interrupção. Logo, os botões não avisam: alguém precisa perguntar.

O projeto começou com uma ficha técnica que dizia o contrário sobre os botões, errava o firmware e citava outro protocolo. **O aparelho ganha do documento.**

### 2. Achar a fronteira entre o aberto e o fechado

O código aberto do Epson Scan 2 mostra comandos da família ESC/I. A tentação era enviá-los ao scanner. O mesmo código, porém, mostra que eles vão para outro programa, o plugin `es2intif`, por uma conexão dentro do computador. Só o plugin fala com o cabo.

```mermaid
flowchart LR
    A[Epson Scan 2<br/>código aberto] -->|ESC/I| B[es2intif<br/>plugin fechado]
    B -->|protocolo desconhecido| C[Scanner]
    D((Gravação USB)) -.->|observa aqui| C
    E[Nosso driver] -->|a mesma língua| C
```

A gravação confirmou: no cabo passa outra língua. Saber onde observar poupou a tentativa errada.

### 3. Gravar o cabo

O Linux tem um módulo, o `usbmon`, que copia o tráfego USB. Um script disparou o `tcpdump` e, em seguida, pediu as digitalizações ao programa da Epson. O essencial:

```bash
sudo modprobe usbmon
sudo tcpdump -i usbmon0 -s 0 -U -w - > bruto.pcap     # todo o USB do computador
scanimage -d "$DISPOSITIVO_EPSON" --mode Color --resolution 300 \
    -l 0 -t 0 -x 210 -y 15 --format=png -o 1-cor300.png
```

O script tinha quatro cuidados que recomendamos copiar:

- **Só o scanner vai para o disco.** `usbmon0` vê tudo, inclusive teclado. Os outros aparelhos eram descartados ainda na memória.
- **O número de série vira `X`**, em ASCII e em UTF-16.
- **Os trechos do firmware viram zeros.** Ficava anotada só a posição deles no arquivo.
- **O scanner começa desligado**, para o envio do firmware entrar na gravação.

### 4. Mudar uma coisa de cada vez

As digitalizações foram escolhidas como um experimento:

| Gravação | O que muda | O que ensina |
|---|---|---|
| Cor, 300 dpi, topo em 0 | Referência | |
| A mesma, repetida | Nada | O que é contador, relógio ou estado |
| Cinza, 300 dpi | Só o modo | Quais bytes dizem "cor" |
| Cor, 300 dpi, topo em 100 mm | Posição e altura | Como o motor conta |
| Cor, 600 dpi | Resolução | Largura, blocos e modo do motor |

Uma segunda rodada trouxe cinza a 600, cor e cinza a 1200, cor a 2400, duas tentativas a 4800 e um cancelamento. As faixas tinham poucos milímetros: para entender o protocolo, bastam.

### 5. Descobrir a gramática antes do significado

Antes de saber o que um comando faz, dá para ver a forma da troca. Aqui, cada comando tem 2 bytes, e `06` é o "ok" do scanner:

```text
Pergunta   > 1B 03                         < 18 00
Ação       > 1E 05                         < 06
Ajuste     > 1E 11   < 06   > parâmetros   < 06
```

`1B 03` se repetia o tempo todo, com poucas respostas possíveis. Pelo momento em que cada uma aparecia, dava para lê-las: `08 00` antes do firmware, `18 00` quando o comando seguinte vinha logo, `58 00` com o carro em movimento. É a pergunta "você está pronto?".

### 6. Transformar números em contas

Este comando apareceu antes de uma página de 290 mm, em cor, a 300 dpi:

```text
1E 41   C1 00  E1 0A  D6 11 00 00  01 01 03 80 80 00 00 64 00 A0  21 00 00 00
```

Lidos com o byte menor primeiro, os campos viram números:

| Bytes | Valor | A conta que fecha |
|---|---|---|
| `C1 00` | 193 | Primeiro pixel, igual em todas |
| `E1 0A` | 2785 | 193 + 2592 pixels de largura |
| `D6 11 00 00` | 4566 | 290 mm a 400 linhas por polegada |
| `21 00 00 00` | 33 | Linhas em cada bloco do USB |

A última linha tem prova independente. Uma linha em cor ocupa 2592 x 3 = 7776 bytes. Em 256 KiB cabem 33 linhas inteiras. São 33 x 7776 = 256.608 bytes, e o cabo mostrava blocos de 256.616. Sobram 8 em cada bloco. E 4566 linhas em blocos de 33 dão 139 blocos, exatamente os que a gravação tem.

Ainda não sabemos o que aqueles 8 bytes dizem. O driver os ignora, e o documento do protocolo registra a dúvida.

**A regra:** uma conta só entra no driver se fechar em todas as gravações. Fechar em uma é coincidência possível.

### 7. Comparar com a resposta certa

A imagem não chega pronta. O que nos deixou decifrá-la foi ter os dois lados: a linha crua no cabo e o PNG que a Epson fez dela.

Só uma linha crua sobreviveu à gravação, por um motivo contado mais abaixo. Bastou. Testamos montagens até a linha bater com a do PNG:

```text
No cabo:    E0 D0 E1 D1 E2 D2 ...       pixels das duas metades, alternados
Esquerda:   E0 E1 E2 ...                1296 pixels, em ordem
Direita:    D216 D217 ... D1295 D0 ... D215     chega girada em 216 pixels
```

Com essa montagem, a correlação com o PNG foi de 0,9875, e caía com qualquer giro ou margem vizinhos. Nas resoluções maiores, o mesmo desenho aparece ampliado: 432, 864 e 1728 pixels.

Uma mancha na folha de teste deu a confirmação no aparelho. Ela atravessava o centro da imagem sem quebra. Nem toda mancha é problema.

### 8. Repetir antes de entender

O primeiro driver era quase um gravador. Cada gravação virou um roteiro em texto, que o programa segue linha por linha:

```text
   1.855  1e 11  < 06  > 04  < 06
   1.849  1e 87  < 06  > 00  <~ 01 00 f4 ff e8 ff
   3.980  1e 01  < 06  > {posicao}  < 06
```

- `>` é o computador e `<` é o scanner.
- `<` exige resposta idêntica. Se não vier, o driver para de enviar.
- `<~` marca uma medida que pode variar: o driver confere só o tamanho.
- `{posicao}` é um valor que o driver calcula.

O nosso conhecimento cresce quando um valor gravado vira um `{nome}`. O que não entendemos continua repetido como foi visto, e isso fica à mostra no arquivo.

### 9. Usar o próprio driver como instrumento

A gravação do USB saiu com um buraco: 310 blocos grandes, vindos do scanner, tinham tamanho e horário, mas nenhum conteúdo. A causa provável é a forma como o Linux entrega a memória ao `usbmon` naquele computador.

Sem essas leituras, faltava a correção de luz. A saída foi repetir os comandos com o nosso driver e guardar o que o scanner respondia. O programa que tentava digitalizar virou a sonda que faltava:

```bash
v39ii-cli scan --height 15 --readings leituras -o faixa.png
```

### 10. Deduzir a correção de luz

Cada pixel do sensor tem um "zero" e uma sensibilidade próprios. Sem corrigir isso, a imagem sai listrada. O scanner mede os dois antes de cada página, com a luz apagada e sobre uma faixa branca interna. O computador calcula uma tabela e a devolve.

Tínhamos a tabela da Epson, na gravação, e as leituras, no nosso driver. Faltava a conta entre elas:

```mermaid
flowchart LR
    A[Leitura escura] --> C[Zero de cada pixel<br/>8 bits]
    B[Leitura branca] --> D[Ganho de cada pixel<br/>8 bits]
    A --> D
    C --> E[Tabela enviada<br/>ao scanner]
    D --> E
```

A parte do zero acompanhou a leitura escura com correlação de 0,995 e 0,999, uma por metade do sensor. A do ganho acompanhou a luz com 0,996 e 0,994. As inclinações deram frações redondas, 1/16 e 1/64, sinal de uma divisão feita de propósito.

A 1200 e 2400 dpi em cor apareceu um byte diferente, `74` em vez de `64`. Nessas duas tabelas, o ganho máximo era 128, justamente onde a escala normal estouraria os 8 bits. A Epson dobra a unidade quando o valor não cabe. O nosso driver faz o mesmo.

A conta não é idêntica à da Epson: um dos níveis ficou 1,5% abaixo. As medidas eram de ligações diferentes do scanner, e não sabemos se essa é a causa. As diferenças estão em [protocolo.md](protocolo.md#calibração-d).

### 11. Provar em faixas, depois na página

Nenhuma resolução estreou em página inteira. A ordem foi:

1. Scanner emulado, que confere os bytes.
2. Faixa de 5 a 15 mm no scanner real.
3. Página inteira no scanner real.

A parte de baixo do vidro, na primeira página inteira, foi calculada: a gravação disponível parava perto de 215 mm do topo. A instrução era tirar o cabo ao menor barulho estranho. O texto saiu nítido até o fim do vidro.

### 12. Medir a imagem, não só olhar

Depois da primeira página em cor, a medição mostrou vermelho, verde e azul desencontrados em 0,2 pixel. O olho mal percebe. O motivo é físico: as cores são lidas uma depois da outra, com o carro andando. O driver compensa um terço de linha crua para cada lado, e o erro medido em PNG caiu para 0,01 pixel a 300 dpi.

A primeira medição do "depois" enganava: vinha de um PDF com JPEG dentro, e o JPEG disfarça esse defeito. **Meça em formato sem perdas.**

### 13. Perguntar sem mexer

Os botões não apareciam em gravação nenhuma, porque o programa da Epson no Linux não os consulta. O primeiro teste repetiu quatro perguntas já gravadas, que nunca moveram o carro, enquanto cada botão era apertado. Resultado: zero mudança em quatro botões.

Havia dois caminhos: gravar o programa da Epson em um Windows virtual ou consultar a documentação do V39 antigo. Michael escolheu o segundo. Ela apontava `1E 85`, e o V39 II respondeu:

| Resposta | `01` | `02` | `03` | `04` | `00` |
|---|---|---|---|---|---|
| Botão | Iniciar | Copiar | E-mail | PDF | nenhum |

Como era um comando nunca visto neste modelo, o teste parava em qualquer resposta fora dessas cinco.

## O caso do carro que não andava

*24 de dezembro, fim da tarde. Um scanner, um livro sobre o vidro e uma digitalização que não acabava.*

O teste do dia eram quatro páginas inteiras: 300, 600, 1200 e 2400 dpi. A de 300 saiu. A de 600 saiu. Então chegou a mensagem: a digitalização de 1200 tinha parado no meio, e parada estava.

O carro, imóvel sob o vidro. Nenhum barulho. O terminal não dizia quanto faltava. O Claude, chamado a depor, declarou que aquilo não era normal e mandou recolher as provas: processos, arquivos, espaço em disco. Depois, sentenciou: tire o cabo.

Michael tentou o Ctrl+C. Nada. Tirou o cabo. Ligou de novo. O carro continuava no meio do vidro, sem dar um pio.

Aí alguém leu as provas.

A página de 1200 estava pronta havia minutos, inteira, sem um arranhão. Quem estava trabalhando era a de **2400**. Tinha 4 minutos e 22 segundos de serviço, 656 MB já gravados e o processador ocupado. Ela não tinha travado. Ela estava *digitalizando*.

A 2400 dpi, o carro anda menos de um milímetro por segundo, em silêncio absoluto. Não havia crime. A vítima estava viva, em pleno expediente, e foi desligada da tomada por ordem do detetive, com cerca de dois terços do caminho feito.

Restava um carro parado no meio do vidro. Empurrar com a mão estava proibido. Com o cabo religado e o programa rodado de novo, ele voltou sozinho para casa. As faixas de conferência bateram com a página anterior sem um pixel de diferença.

Na segunda sessão, o programa já mostrava a porcentagem e um aviso: *"A 2400 dpi, o carro parece parado, mas anda."* Ninguém tocou no cabo. O contador subiu até o fim, em **403 segundos**, e entregou 20.400 x 28.082 pixels. A avaliação do Michael para as páginas daquele dia coube em uma palavra: "perfeitas!".

**O que ficou da história:**

- Um programa lento e calado é igual, visto de fora, a um programa travado. Mostre o progresso.
- Antes de tirar o cabo, veja se o arquivo de saída está crescendo.
- O culpado era o conselho, não o scanner.

## A arquitetura do driver

São quatro peças. O núcleo sabe falar com o scanner e não sabe quem o chamou.

```mermaid
flowchart TB
    U1[Terminal] --> CLI[v39ii-cli]
    U2[scanimage, simple-scan] --> SANE[sane-v39ii<br/>biblioteca do SANE]
    U3[Janela e botões] --> GUI[v39ii-gui<br/>Iced]
    CLI --> CORE
    SANE --> CORE
    GUI --> CORE
    subgraph CORE[v39ii-core]
        direction TB
        P[params, plan<br/>área em passos e linhas] --> R[recipe, protocol<br/>roteiro e conversa]
        R --> T[Transport<br/>troca de bytes]
        R --> K[calibration<br/>correção de luz]
        R --> I[image<br/>montagem das linhas]
    end
    T --> USB[nusb] --> S[Scanner]
    T -.-> E[Scanner emulado<br/>nos testes]
```

| Peça | O que faz |
|---|---|
| `v39ii-core` | USB, firmware, protocolo, correção de luz, imagem e erros com dica |
| `v39ii-cli` | Diagnóstico e digitalização no terminal |
| `sane-v39ii` | Tradução para o SANE, em uma biblioteca que os programas carregam |
| `v39ii-gui` | Janela com páginas, recorte, ajustes, PDF, OCR, botões e impressão |

### O caminho de uma página

```mermaid
sequenceDiagram
    participant P as Programa
    participant D as Driver
    participant S as Scanner
    P->>D: área, cor e resolução
    D->>S: está pronto? (1B 03)
    opt sem firmware
        D->>S: firmware
        S-->>D: pronto, uns 9 s depois
    end
    D->>S: ajustes do sensor e da luz
    S-->>D: leituras escura e branca
    D->>S: tabela de correção
    D->>S: leva o carro ao topo da área
    D->>S: começa a imagem (1E 47)
    loop cada bloco, até 256 KiB
        S-->>D: linhas cruas
        D-->>P: linhas montadas
    end
    D->>S: encerra (1B 40)
    S-->>D: ok, quando o carro volta
```

### Escolhas de projeto que valem explicação

- **O transporte é uma peça trocável.** O protocolo só conhece "enviar" e "receber". Nos testes, um scanner emulado ocupa o lugar do cabo.
- **A imagem flui em linhas.** Uma página em cor a 2400 dpi tem 1,7 GB. Uma thread lê o scanner, e o programa consome as linhas. Se ele parar de consumir e 256 MB se acumularem, a imagem é descartada, mas o scanner termina.
- **Cancelar não para o carro.** No cancelamento gravado, o Epson Scan 2 não mandou comando especial: leu a página até o fim e encerrou. Fazemos igual. Um comando de parada pode existir, mas não o vimos.
- **O primeiro erro encerra a conversa.** Depois de uma resposta inesperada, o próximo byte poderia ser entendido como outra coisa. O driver para e pede para religar o cabo.
- **O firmware é conferido antes do envio.** Se o SHA-256 não for o do arquivo visto na gravação, nada é enviado.
- **O número de série não sai do núcleo.** Ele é apagado das leituras antes de chegar a quem chamou.
- **O SANE roda dentro do programa dos outros.** Um erro grave nosso vira um código de erro do SANE em vez de derrubar o simple-scan.
- **A janela não prende o scanner.** Ela o abre a cada 250 ms, pergunta dos botões e solta, para outros programas poderem usá-lo.

### Os três scanners de mentira

Eles têm nomes parecidos e provam coisas diferentes:

| Qual | O que prova | O que não prova |
|---|---|---|
| **Emulado**, nos testes do Cargo | Que os bytes enviados são iguais aos da gravação, na ordem, e que erros param a conversa | Que o aparelho aceita uma área nunca gravada |
| **Simulado**, com `V39II_SIMULATE=1` | Que a janela e o SANE funcionam do começo ao fim | Nada sobre USB ou protocolo |
| **Virtual**, em uma máquina QEMU, usado nos marcos 1 e 2 | Que a detecção, a permissão e a reserva do USB funcionam | Nada sobre digitalizar |

O emulado compara o driver com bytes extraídos direto da gravação, não com o roteiro que o driver usa. Se os dois viessem do mesmo arquivo, um erro nele passaria despercebido.

## Os comandos do trabalho

Os de captura estão na técnica 3. Estes são os do dia a dia:

```bash
# Construir e conferir
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check

# Falar com o scanner, do mais inofensivo ao que move o carro
v39ii-cli list                                   # só lista
v39ii-cli descriptors                            # abre e mostra os canais
v39ii-cli firmware                               # envia o firmware
v39ii-cli buttons                                # mostra os botões apertados
v39ii-cli scan --height 15 -o faixa.png          # 15 mm do topo
v39ii-cli scan --dpi 600 -o pagina.png           # página inteira

# Pelo SANE
scanimage -L
SANE_DEBUG_V39II=1 scanimage -L                  # com o log do driver
V39II_SIMULATE=1 scanimage -d v39ii:simulated --format=png -o teste.png

# Permissão de acesso ao USB
getfacl "$(v39ii-cli list | cut -d' ' -f1)"

# Investigar um processo que parece parado
ps -o etime,time,stat,args -C v39ii-cli          # tempo decorrido e de processador
ls -l pagina.png                                 # o arquivo está crescendo?
```

## Os becos sem saída

| O que tentamos ou supusemos | O que aconteceu | O que fizemos |
|---|---|---|
| Confiar na ficha técnica inicial | Errava o protocolo, o firmware, os botões e a regra de permissão | Passou a valer o que o aparelho mostra |
| Exigir respostas idênticas às gravadas | O primeiro `scan` real parou em `1E 87`. As cinco gravações coincidiam porque o scanner não foi religado entre elas | Separamos medida de resposta fixa |
| Encerrar o `tcpdump` com um sinal | O sistema recusou, e o fim da última gravação se perdeu | O segundo script encerrava de outro modo |
| Copiar o firmware de novo na segunda rodada | A cópia era somente leitura, e o script falhou | Corrigimos o script |
| Gravar 4800 dpi | O próprio Epson Scan 2 recusou, com a mensagem "Document feeder out of documents". O scanner nem tem alimentador | Ficou de fora: sem gravação, não há comando |
| Achar o comando de cancelar | A gravação do cancelamento não mostra nenhum | Lemos até o fim, como a Epson |
| Ler os botões com as perguntas conhecidas | Nenhuma muda | Documentação do V39 antigo |
| Medir as franjas de cor em PDF | O JPEG escondia o defeito | Medimos em PNG |
| Testar o USB virtual com o `dummy_hcd` | O kernel do Ubuntu não traz esse módulo | Usamos `usbip-core` e `vhci-hcd` |
| Janela em egui, depois a primeira em Iced | Michael queria a janela igual ao desenho dele, não parecida | Refizemos, comparando lado a lado com o desenho |
| JPEG XL com perdas | Os codificadores que achamos em Rust são GPL ou AGPL | Só sem perdas |

---

# Parte 2: como se faz

Este guia serve para um scanner USB que funciona com um programa fechado e não funciona com um livre. O nosso caso foi Linux, mas a lógica vale para outros aparelhos e sistemas.

## Antes de começar

**Veja se alguém já fez.** Procure o ID USB na [lista de aparelhos do SANE](http://www.sane-project.org/sane-supported-devices.html) e em repositórios públicos. Um modelo irmão documentado economiza dias.

**Confira o que você pode fazer.** As regras sobre engenharia reversa e interoperabilidade mudam de país para país, e a licença do programa também conta. Este texto não é orientação jurídica. O que fizemos: observar o tráfego do nosso próprio aparelho, sem descompilar programas, e não distribuir nada da fabricante.

**Aceite o risco.** Comando errado pode forçar o motor ou gravar na memória permanente. O guia reduz esse risco, mas não o elimina.

**O que você precisa:**

- O aparelho, funcionando com o programa oficial.
- Um computador em que você possa gravar o USB.
- Uma folha de teste sem dados pessoais, com cores vivas, texto e bordas nítidas.
- Paciência para testes de 15 mm.

## O caminho

```mermaid
flowchart TD
    A[1. Descritores] --> B[2. Programa oficial digitaliza]
    B --> C[3. Gravações controladas]
    C --> D[4. Gramática e contas]
    D --> E[5. Emulador]
    E --> F[6. Repetição no aparelho]
    F -->|resposta estranha| D
    F --> G[7. Imagem e calibração]
    G -->|falta uma leitura| F
    G --> H[8. Generalizar em faixas]
    H -->|falta um modo| C
    H --> I[9. SANE e janela]
```

Cada passo termina com uma condição. Não avance sem ela.

### 1. Conheça o aparelho

```bash
lsusb                                  # ache o ID, no formato 04b8:013f
sudo lsusb -v -d VENDOR:PRODUTO
```

Anote classe, interfaces e endpoints. Se a classe for padrão, como *Still Image* (`06`), talvez você nem precise de um driver novo.

**Avance quando** um programa seu abrir o aparelho e reservar a interface, sem `sudo` e sem enviar nada. No Linux, isso pede uma regra udev. A [nossa](../packaging/udev/65-epson-v39ii.rules) usa `uaccess`, que libera o aparelho só para quem está na sessão. Não use `MODE="0666"`, que libera para todos.

### 2. Faça o programa oficial funcionar

Instale-o e digitalize uma folha. Se houver código aberto, leia para descobrir qual parte fala com o USB.

**Avance quando** uma digitalização sair certa. Sem isso, não há o que gravar.

### 3. Grave

Descubra o barramento do aparelho no `lsusb`, desligue-o e comece:

```bash
sudo modprobe usbmon
sudo tcpdump -i usbmonN -s 0 -w bruto.pcap      # N é o número do barramento
```

Religue o aparelho e digitalize. Depois, extraia a conversa:

```bash
tshark -r bruto.pcap -Y 'usb.device_address == D && usb.transfer_type == 3 && usb.capdata' \
    -T fields -e frame.time_relative -e usb.endpoint_address -e usb.capdata
```

`D` é o endereço do aparelho, que muda a cada reconexão. O `3` seleciona as transferências *bulk*. A saída tem horário, canal e bytes: é a matéria-prima de tudo.

Grave uma ação por arquivo e mude uma variável por vez:

- [ ] Ligar o aparelho e fazer a primeira digitalização
- [ ] Repetir a mesma, sem mudar nada
- [ ] Repetir a mesma, depois de religar o cabo (nós não fizemos, e fez falta)
- [ ] Cor e cinza
- [ ] Outro topo, outra altura
- [ ] Cada resolução
- [ ] Cancelar no meio
- [ ] Botões, se o programa oficial os usar

Guarde também a imagem final de cada uma. Ela é o gabarito.

> **Cuidado com o que a gravação leva.** Ela pode conter o que você digitou no teclado, o número de série, o firmware da fabricante e a imagem da folha. Não a publique.

**Avance quando** as leituras tiverem conteúdo. Se as grandes vierem vazias, como as nossas, siga assim mesmo: no passo 6 o seu driver as recupera.

### 4. Decifre

Nesta ordem, do mais fácil ao mais difícil:

1. **A forma.** O que é código, o que é "ok", o que vem depois.
2. **O estado.** Qual pergunta se repete, e quais respostas ela tem.
3. **O fixo.** O que não muda em nenhuma gravação.
4. **O variável.** Para cada byte que muda, ache a conta com largura, altura, topo ou resolução.
5. **O resto.** Marque como desconhecido e repita como foi visto.

Pistas que renderam aqui: potências de 2 (limites de bloco), 1200 (passos por polegada), inteiros com o byte menor primeiro e somas de verificação no fim de envios grandes. Um firmware se reconhece comparando os envios grandes com os arquivos instalados pelo programa oficial.

Marque cada achado, sem exceção:

- **Comprovado:** está na gravação.
- **Deduzido:** a conta fecha, a interpretação é sua.
- **Hipótese:** veio de outro modelo ou de um palpite.

**Avance quando** as contas reproduzirem todas as gravações, não só uma.

### 5. Construa o emulador antes do driver

Um programa que faz o papel do scanner: aceita só os bytes gravados, na ordem gravada, e devolve as respostas gravadas. Extraia os dados dele direto da gravação, por um caminho separado do que alimenta o driver.

Teste também o que deve falhar: resposta errada, bloco curto, scanner que nunca fica pronto, modelo diferente.

**Avance quando** o driver passar byte a byte e parar em cada erro provocado.

### 6. Repita no aparelho

Comece pelo que não move nada: identificação, estado, firmware. Depois, a menor faixa gravada.

- Um limite de tempo em cada troca.
- Parada no primeiro erro, com o comando e a resposta na mensagem.
- Alguém ao lado, pronto para tirar o cabo se houver barulho.
- Todas as leituras salvas em arquivo.

Espere uma parada por rigor demais. Se uma resposta difere da gravada, descubra se é medida ou erro antes de aceitá-la.

**Avance quando** a faixa terminar e o carro voltar ao início.

### 7. Monte a imagem e corrija a luz

Compare a linha crua com o gabarito. Teste, nesta ordem: bytes alternados, metades trocadas ou giradas, margem, ordem das cores, curva de tons. Use correlação, que aceita diferença de brilho.

Para a correção de luz, use as tabelas do programa oficial no começo. Elas servem só para o aparelho que as gerou. Depois, ache a conta com as suas leituras: faça o gráfico de cada parte da tabela contra o escuro e contra o branco e procure retas.

**Avance quando** uma folha colorida sair com as cores certas e sem listras, usando a sua tabela.

### 8. Generalize em passos curtos

Troque valores gravados por calculados, um por vez. Limite o motor à área do vidro no próprio código. Para cada resolução nova: emulador, faixa, página.

**Avance quando** cancelar no meio e digitalizar de novo funcionar. É o teste que mais imita a vida real.

### 9. Entregue aos programas

No Linux, um backend SANE atende o simple-scan, o `scanimage` e outros. Tropeços que o código do SANE nos ensinou a evitar:

- O carregador procura funções com o nome do backend, como `sane_v39ii_init`, e não só `sane_init`.
- `sane_cancel` pode ser chamada de dentro de um tratador de sinal. Ali, só marque uma variável.
- Prefira uma lista de resoluções a uma faixa contínua.
- Não deixe um `panic` do Rust atravessar para o programa em C.

A lista completa está em [plano.md](plano.md#regras-do-sane-para-o-backend).

## Dez regras que levamos

1. O aparelho ganha do documento.
2. Mude uma coisa por vez.
3. Não envie comando que você não viu ou não consegue justificar.
4. Separe o provado do deduzido, por escrito.
5. Pare no primeiro erro.
6. Teste em 15 mm antes de testar em 297.
7. Meça em formato sem perdas.
8. Mostre o progresso. Lento e travado têm a mesma cara.
9. Não publique firmware, gravações nem número de série.
10. Escreva o que não funcionou. Alguém vai tentar de novo, talvez você.

---

# O que está provado e o que não está

Situação em 24 de dezembro de 2026.

**Provado no scanner real:**

- Detecção sem `sudo` e envio do firmware.
- Página inteira em cor a 300, 600, 1200 e 2400 dpi pela linha de comando, e a 300 dpi pelo simple-scan.
- Página inteira em cinza a 300 dpi, pelo SANE. Faixas de 10 mm em cinza a 600 e 1200.
- Correção de luz própria, ordem das cores e alinhamento entre elas.
- Cancelar no meio pelo simple-scan e digitalizar de novo.
- Volta do carro depois de tirar o cabo, observada uma vez.
- Digitalizar pela janela.
- O pacote `.deb` da versão 0.1.0: instalado no Ubuntu 26.04 e usado para digitalizar.
- Os quatro botões. PDF, E-mail e Iniciar funcionaram na janela. No Copiar, foi testado o aviso que existia antes da impressão.

**Passou só no emulado, no simulado ou em ambiente virtual:**

- Cinza a 2400 dpi, que é lido em cor e convertido.
- O novo Ctrl+C da linha de comando.
- Página de 1200 e 2400 dpi com ajustes de imagem e OCR, na janela.
- Impressão pelo botão Copiar, testada em impressora virtual, nunca em papel.

**Implementado, sem teste registrado no scanner:**

- Mais de 300 dpi pelo simple-scan.
- Enviar o firmware cinco vezes seguidas, critério do marco 3.

**Deduzido ou desconhecido:**

- Os 8 bytes no fim de cada bloco.
- O que mede a resposta de `1E 87`.
- Para que servem duas das passadas de calibração e parte das leituras de memória. O driver as repete.
- A curva de tons, ajustada em uma única linha.
- A causa de uma linha vertical muito fina a 2400 dpi, provavelmente uma emenda do sensor.
- Por que 4800 dpi foi recusado.

Todos os testes reais foram feitos em **um único aparelho**, em um computador com Ubuntu 26.04. Se você tem um V39 II, o seu resultado, bom ou ruim, é informação nova.

# Para ir mais fundo

| Assunto | Onde |
|---|---|
| O código, arquivo por arquivo, para quem aprende Rust | [guia-do-codigo.md](guia-do-codigo.md) |
| Comandos, estados e contas | [protocolo.md](protocolo.md) |
| Dados do USB e erros da ficha técnica | [hardware-e-protocolo.md](hardware-e-protocolo.md) |
| Instalar o programa da Epson e gravar | [captura-usb.md](captura-usb.md) |
| Marcos, decisões técnicas e regras do SANE | [plano.md](plano.md) |
| Os roteiros gravados | [`crates/v39ii-core/recipes`](../crates/v39ii-core/recipes) |
| O scanner emulado | [`protocol_tests.rs`](../crates/v39ii-core/src/protocol_tests.rs) |
