# Worker interactions Discord — Specula

Endpoint HTTPS qui reçoit les clics sur les boutons 👍/👎 des embeds Specula
et la modale de commentaire, puis dépose chaque retour dans le salon
`#specula-feedback` (créé automatiquement au premier clic). Le cycle de
veille GitHub Actions vide cette file dans `article_feedback`.

Gratuit : Cloudflare Workers free tier (100 000 requêtes/jour).

## Déploiement (une seule fois, ~10 min)

1. **Cloudflare** → dash.cloudflare.com → **Workers & Pages** → **Create** →
   **Create Worker** → nom : `specula-interactions` → **Deploy**.
2. Onglet **Edit code** → supprimer le contenu → coller `specula-interactions.js`
   → **Deploy**.
3. **Variables and Secrets** (Settings) → ajouter :
   - `DISCORD_PUBLIC_KEY` = *Public Key* de ton application Discord
     (portail dev → ton app → **General Information**)
   - `BOT_TOKEN` = le token du bot Specula
   - (optionnel) `FEEDBACK_CHANNEL_ID` si tu veux fixer le salon de file
4. Copier l'URL du worker (`https://specula-interactions.<compte>.workers.dev`).
5. **Portail dev Discord** → ton app → **General Information** →
   **Interactions Endpoint URL** = `https://<worker>/` → Save.
   Discord envoie un PING de vérification : si le worker répond, le endpoint
   passe en vert.

## Vérification

- `curl https://<worker>/` → `specula-ok`
- Cliquer 👍 sur un embed → réponse éphémère « 👍 Noté, merci ! »
- Cliquer 👎 → modale → envoyer → message JSON dans `#specula-feedback`
- Prochain cycle de veille : les retours sont importés et le salon vidé.
