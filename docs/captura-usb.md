# Instalar o Epson Scan 2 e capturar o USB

Preparação do marco 3. **Só siga depois que o dono do projeto aceitar instalar o plugin proprietário da Epson.** Estes passos ainda não foram testados no Ubuntu 26.04.

## 1. Instalar

Baixe o bundle **x86_64 .deb** na [página oficial](https://support.epson.net/linux/en/epsonscan2.php) para `~/Downloads` e tire o cabo do scanner. Extraia e simule a instalação:

```bash
cd ~/Downloads
sha256sum epsonscan2-bundle-*.x86_64.deb.tar.gz
tar xzf epsonscan2-bundle-*.x86_64.deb.tar.gz
cd epsonscan2-bundle-*.x86_64.deb/
apt install -s ./core/*.deb ./plugins/*.deb
```

Na versão 6.7.94.0, o hash registrado no FreeBSD é `c576ddf6f2478f3598791cdb52f9ae6e37476e653bb7ec6c7b568bcc090d9311`. Se o da mesma versão for diferente, pare.

Se a simulação não der erro:

```bash
sudo apt install ./core/*.deb ./plugins/*.deb
```

Se faltar dependência, não force. Um relato no Arch só teve sucesso com os arquivos do pacote RPM, não com os do DEB.

## 2. Provar que digitaliza

Conecte o scanner e troque `NOME` pelo texto que começa com `epsonscan2:`:

```bash
scanimage -L
scanimage -d 'NOME' --resolution 300 --format=png -o ~/teste.png
```

`Error during device I/O` sugere firmware não carregado: reconecte o cabo e tente mais uma vez. Sem uma digitalização que funcione, não há o que capturar.

## 3. Capturar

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
