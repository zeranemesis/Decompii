zbus 5.19.0 (crates.io, licence MIT), sans ses exemples ni ses tests, avec une seule correction : un champ ou un drapeau inconnu dans un message
est ignoré au lieu de couper la connexion (RUSTSEC-2026-0724, corrigée par ses auteurs en 6.9.0 seulement).
Ne sert qu'à accesskit (lecteurs d'écran sous Linux). À retirer, avec `[patch.crates-io]`, quand accesskit passera à zbus 6.
