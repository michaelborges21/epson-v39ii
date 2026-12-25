[🇺🇸 English](plan.md) · **🇧🇷 Português**

# Plano do driver

Avance um marco por vez, com o aval do dono do projeto. O estado atual está no `CLAUDE.md`.

## Escopo da primeira versão

- Cor e cinza em 8 bits, a 300, 600 e 1200 dpi.
- 75 e 150 dpi por redução no computador.
- 2400 dpi também entrou, depois da segunda gravação.
- 4800 dpi fica para depois. A interface gráfica é o marco 5 e os botões, o 6.

As capturas confirmaram 300, 600, 1200 e 2400 dpi pelo cabo.

## Marcos

### 1. Detecção USB

- Sem `sudo`, a CLI encontra `04b8:013f`, reserva a interface 0 e mostra os endpoints.
- Sem permissão ou sem scanner, o erro diz o que fazer.

### 2. Esqueleto SANE

- `scanimage -L` lista o V39 II, e `scanimage -A` mostra as opções.
- No modo simulado, `scanimage` e simple-scan salvam uma imagem de teste, e cancelar no meio não trava.
- Um `panic` forçado vira erro SANE e não derruba o aplicativo.

### 3. Firmware e protocolo

O código repete a gravação de 300 dpi em cinza e salva as leituras do sensor que ela não guardou.

- `docs/protocolo.md` descreve as mensagens. O roteiro em `crates/v39ii-core/recipes` traz cada uma, com o horário na gravação.
- O replay da captura passa nos testes, sem hardware. Os dados de teste não levam firmware nem número de série.
- `v39ii-cli firmware` leva o scanner recém-ligado ao estado pronto cinco vezes seguidas.
- `v39ii-cli scan` salva um PNG reconhecível da faixa de 15 mm no topo do vidro.

**Portão:** se a captura não explicar o protocolo, pare e leve a escolha ao dono: ampliar a captura, chamar o `es2intif` como processo externo (mantém uma dependência fechada) ou encerrar.

### 4. Primeira varredura

O `v39ii.conf` foi dispensado: o firmware é procurado em `~/v39ii-firmware` e na pasta do Epson Scan 2.

- `v39ii-cli scan` salva uma página inteira em PNG, a 300 dpi, em cor e em cinza, com dimensões e cores certas.
- `scanimage` e simple-scan digitalizam uma página A4 inteira.
- Cancelar devolve o carro à origem, e a varredura seguinte funciona.
- As outras resoluções entram depois que 300 dpi estiver estável.

### 5. Interface gráfica

- A janela segue o desenho do dono: os mesmos campos, com os mesmos valores, cores e medidas.
- Sem terminal, a pessoa faz a prévia, escolhe a área, digitaliza várias páginas e salva em PDF, PNG, JPEG ou JPEG XL.
- O progresso aparece durante toda a varredura, inclusive nos 7 minutos de 2400 dpi.
- Cancelar ou fechar no meio devolve o carro à origem, e a varredura seguinte funciona.
- Nenhuma imagem se perde sem aviso.

## Decisões técnicas

- **`nusb` em vez de `rusb`:** não depende da libusb, permite várias transferências na fila e cancela as pendentes.
- **Transporte atrás do trait `Transport`**: os testes usam capturas gravadas, e trocar de biblioteca afeta um só arquivo.
- **Imagem em fluxo de linhas:** um A4 colorido a 4800 dpi tem 6,87 GB. Nunca guarde a página inteira na memória.
- **Bibliotecas de imagem com licença livre:** `pdf-writer`, `jpeg-encoder` e `zune-jpegxl`. O JPEG XL com perdas ficou de fora: `jpegxl-rs` é GPL-3 e `jxl-encoder` é AGPL, e este repositório usa a Apache 2.0.
- **OCR com o programa `tesseract`:** roda à parte e é opcional.
- **Janela com Iced:** escolha do dono. Toda em Rust, em X11 e Wayland, sem depender do ambiente gráfico. Ela fala direto com o `v39ii-core`, sem passar pelo SANE, e por isso mostra os erros com a dica.

## Regras do SANE para o backend

Levantadas no código do SANE 1.4.0 e do simple-scan 48.1:

- **Símbolos:** o carregador procura `sane_v39ii_init`, `sane_v39ii_open` e assim por diante. Só com os nomes genéricos, o backend carrega e não funciona.
- **Descarga:** o SANE chama `dlclose` em `sane_exit`, mas o `nusb` mantém uma thread viva. Ligue a biblioteca com `-z nodelete`.
- **Cancelamento:** o `scanimage` chama `sane_cancel` dentro de um tratador de sinal. Ali, só marque um `AtomicBool`; a limpeza fica para a thread de leitura.
- **Leitura:** `sane_read` bloqueia até ter dados. Com zero bytes, o simple-scan repete a chamada sem pausa.
- **Resolução:** use lista de valores, não faixa. O simple-scan multiplica o valor pelo passo da faixa.
- **Área:** `tl-x`, `tl-y`, `br-x` e `br-y` são faixas em milímetros.
- **Opções:** a contagem fica no índice 0. `source` tem `Flatbed`; `mode` tem `Color` e `Gray`.
- **Memória do FFI:** descritores e strings vivem no handle até `sane_close`.
- **Instalação:** a biblioteca vai para `/usr/lib/x86_64-linux-gnu/sane/libsane-v39ii.so.1`, e `/etc/sane.d/dll.d/v39ii` contém a linha `v39ii`.

## Regra udev

`65-epson-v39ii.rules` precisa ficar entre 60 e 73:

- Antes da `73-seat-late.rules`, que aplica o `uaccess`.
- Depois da `60-libsane1.rules`, que desliga a suspensão USB de quem já tem `libsane_matched`.

Mantenha `ACTION!="remove"`: desde o systemd 258, uma regra restrita a `add` não basta.

## Testar o USB sem o scanner

No marco 1, um V39 II virtual foi criado em uma VM QEMU com o kernel 6.8 do Ubuntu e os módulos `usbip-core` e `vhci-hcd`. Um programa em C anexa um socketpair em `/sys/devices/platform/vhci_hcd.0/attach` e responde com os descritores. O kernel do Ubuntu não traz o `dummy_hcd`. Esse programa não está no repositório; com o scanner na mesa, o teste direto é mais simples.
