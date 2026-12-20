# SpaceLens

Analisador de disco para Windows, escrito em Rust. Mostra o que está ocupando espaço: maiores arquivos e pastas, duplicados e arquivos antigos, numa interface escura e moderna.

## Recursos
- Varredura paralela muito rápida (jwalk + rayon)
- Duplicados por conteúdo: tamanho → hash parcial → hash completo (BLAKE3)
- Visão geral por tipo de arquivo, extensões mais pesadas e sugestões
- Maiores arquivos, maiores pastas e arquivos sem uso há anos, com busca e filtro de tamanho
- Remoção segura: tudo vai para a Lixeira do Windows, com confirmação
- Arraste uma pasta para a janela ou passe o caminho como argumento

## Compilar
```powershell
cargo build --release
```
O executável fica em `target\release\spacelens.exe`.
