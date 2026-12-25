[🇺🇸 English](usb-capture.md) · **🇧🇷 Português**

# Instalar o Epson Scan 2 e capturar o USB

Preparação do marco 3. Em 2026-12-23, o Epson Scan 2 6.7.80.0 com o plugin 1.0.0.6 instalou e digitalizou no Ubuntu 26.04.1 com o scanner real, e a primeira captura foi feita. **Mantenha-o instalado** até o nosso driver digitalizar.

## 1. Instalar

Baixe o bundle **x86_64 .deb** na [página oficial](https://support.epson.net/linux/en/epsonscan2.php) para `~/Downloads` e tire o cabo do scanner. Extraia e simule a instalação:

```bash
cd ~/Downloads
sha256sum epsonscan2-bundle-*.x86_64.deb.tar.gz
tar xzf epsonscan2-bundle-*.x86_64.deb.tar.gz
cd epsonscan2-bundle-*.x86_64.deb/
apt install -s ./core/*.deb ./plugins/*.deb
```

Se a simulação não der erro:

```bash
sudo apt install ./core/*.deb ./plugins/*.deb
```

Se faltar dependência, não force. Um relato no Arch só teve sucesso com os arquivos do pacote RPM, não com os do DEB.

## 2. Provar que digitaliza

Reconecte o scanner, coloque uma folha no vidro e rode:

```bash
scanimage -L
scanimage -d "$(scanimage -f '%d%n' | grep '^epsonscan2' | head -1)" --mode Color --resolution 300 --format=png -o ~/teste.png
```

- O dispositivo da Epson começa com `epsonscan2:`. O nosso começa com `v39ii:`.
- Sem `--mode`, a imagem sai em 1 bit, só preto e branco.
- O nome `epsonscan2:` contém o **número de série**: apague-o antes de colar a saída em qualquer lugar. O `esci2` nesse nome é um texto fixo do programa, não o protocolo usado.

`Error during device I/O` sugere firmware não carregado: reconecte o cabo e tente mais uma vez. Sem uma digitalização que funcione, não há o que capturar.

## 3. Capturar

A primeira captura foi feita com o script `capturar_v39ii.py`, que não está neste repositório. Ele grava só o tráfego do scanner, mascara o número de série e zera os trechos do firmware. O resultado fica em `~/v39ii-captura.tar.xz`, e a cópia do firmware, em `~/v39ii-firmware`. A primeira rodada perdeu o fim da última etapa: o `tcpdump` recusou o sinal de parada, e o script empacotou o arquivo antes de gravar tudo. O `capturar_v39ii_2.py`, da segunda rodada, corrigiu isso e gravou 1200 e 2400 dpi, cinza a 600 e o cancelamento. O Epson Scan 2 recusou 4800 dpi. Outra rodada deve usar uma ferramenta em Rust, a pedido do dono. O modo manual abaixo ainda não foi testado.

**Antes de começar:**

- A captura bruta grava todo o barramento, inclusive um teclado ligado nele. Não digite senhas.
- Use uma folha sem dados pessoais: a imagem vai junto.
- O arquivo contém o firmware e o número de série. Não o publique nem o versione, mesmo filtrado.

Comece com o scanner desplugado. Troque o `1` de `usbmon1` pelo barramento que o `lsusb` mostra para ele:

```bash
sudo modprobe usbmon
sudo tshark -i usbmon1 -w /tmp/v39ii-bruto.pcapng
```

Plugue o scanner, abra o Epson Scan 2, digitalize uma área pequena a 300 dpi em cor e pare com Ctrl+C. Depois filtre, trocando `15` pelo `Device` atual no `lsusb`:

```bash
sudo tshark -r /tmp/v39ii-bruto.pcapng -Y 'usb.device_address == 15' -w /tmp/v39ii.pcapng
```

O endereço muda a cada reconexão. Se o scanner se reconectar sozinho durante a captura, inclua todos os endereços que ele usou.

As próximas capturas estão em "O que falta descobrir", em `docs/hardware-e-protocolo.md`. Grave uma ação por arquivo, para facilitar a comparação.
