// Specula — Discord interactions endpoint (Cloudflare Worker, free tier).
//
// Receives button clicks on Specula embeds, answers Discord within the 3s
// window, and queues the feedback as JSON messages in #specula-feedback.
// The Specula watch cycle drains that channel into article_feedback.
//
// Secrets (Worker → Settings → Variables and Secrets):
//   DISCORD_PUBLIC_KEY : application public key (Discord dev portal)
//   BOT_TOKEN          : the Specula bot token
//
// Deploy: Cloudflare dashboard → Workers → Create Worker → paste this file
// → Deploy. Then set the Interactions Endpoint URL in the Discord dev portal
// to https://<worker>.<subdomain>.workers.dev/

const FEEDBACK_CHANNEL = "specula-feedback";
const UP = "specula:up";
const DOWN = "specula:down";
const DOWN_MODAL = "specula:down:reason";

function hexToBytes(hex) {
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

async function verifySignature(env, timestamp, body, signatureHex) {
  const key = await crypto.subtle.importKey(
    "raw",
    hexToBytes(env.DISCORD_PUBLIC_KEY),
    { name: "Ed25519" },
    false,
    ["verify"],
  );
  const data = new TextEncoder().encode(timestamp + body);
  return crypto.subtle.verify(
    { name: "Ed25519" },
    key,
    hexToBytes(signatureHex),
    data,
  );
}

function articleUrl(interaction) {
  const url = interaction?.message?.embeds?.[0]?.url;
  return typeof url === "string" && url.startsWith("http") ? url : null;
}

async function discordApi(env, method, path, body) {
  const res = await fetch(`https://discord.com/api/v10${path}`, {
    method,
    headers: {
      Authorization: `Bot ${env.BOT_TOKEN}`,
      "Content-Type": "application/json",
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!res.ok) {
    throw new Error(`Discord API ${method} ${path} → ${res.status}`);
  }
  return res.status === 204 ? null : res.json();
}

let cachedChannelId = null;

async function feedbackChannelId(env, guildId) {
  if (cachedChannelId) return cachedChannelId;
  if (env.FEEDBACK_CHANNEL_ID) {
    cachedChannelId = env.FEEDBACK_CHANNEL_ID;
    return cachedChannelId;
  }
  const channels = await discordApi(env, "GET", `/guilds/${guildId}/channels`);
  const found = channels.find(
    (c) => c.type === 0 && c.name.toLowerCase() === FEEDBACK_CHANNEL,
  );
  if (found) {
    cachedChannelId = found.id;
    return cachedChannelId;
  }
  const created = await discordApi(env, "POST", `/guilds/${guildId}/channels`, {
    name: FEEDBACK_CHANNEL,
    type: 0,
  });
  cachedChannelId = created.id;
  return cachedChannelId;
}

async function enqueue(env, interaction, verdict, comment) {
  const url = articleUrl(interaction);
  if (!url || !interaction.guild_id) return;
  const channelId = await feedbackChannelId(env, interaction.guild_id);
  await discordApi(env, "POST", `/channels/${channelId}/messages`, {
    content: JSON.stringify({ u: url, v: verdict, c: comment || "" }),
  });
}

function ephemeral(content) {
  return {
    type: 4,
    data: { content, flags: 64 },
  };
}

function downModal() {
  return {
    type: 9,
    data: {
      custom_id: DOWN_MODAL,
      title: "Non pertinent — pourquoi ?",
      components: [
        {
          type: 1,
          components: [
            {
              type: 4,
              custom_id: "reason",
              style: 2,
              label: "Explique en une phrase ce qui ne va pas",
              placeholder: "ex : podcast business, hors sujet, déjà vu…",
              required: false,
              max_length: 400,
            },
          ],
        },
      ],
    },
  };
}

export default {
  // ctx.waitUntil keeps the enqueue running after the response is sent —
  // Discord requires an answer within 3s, the queue write must not block it.
  // The outer try/catch guarantees Discord ALWAYS gets a valid callback:
  // any uncaught error would otherwise surface as a 500 and Discord shows
  // "the application did not respond".
  async fetch(request, env, ctx) {
    try {
      return await handle(request, env, ctx);
    } catch (e) {
      console.log("fatal:", e);
      return Response.json(ephemeral("Erreur interne, réessaie."));
    }
  },
};

async function handle(request, env, ctx) {
    if (request.method === "GET") return new Response("specula-ok-v3");
    if (request.method !== "POST") return new Response("method", { status: 405 });

    const body = await request.text();
    const timestamp = request.headers.get("x-signature-timestamp") || "";
    const signature = request.headers.get("x-signature-ed25519") || "";
    let valid = false;
    try {
      valid = await verifySignature(env, timestamp, body, signature);
    } catch {
      valid = false;
    }
    if (!valid) return new Response("invalid signature", { status: 401 });

    const interaction = JSON.parse(body);
    if (interaction.type === 1) return Response.json({ type: 1 }); // PING

    try {
      if (interaction.type === 3) {
        const id = interaction.data?.custom_id;
        if (id === UP) {
          ctx.waitUntil(
            enqueue(env, interaction, "useful", "").catch((e) =>
              console.log("enqueue failed:", e),
            ),
          );
          return Response.json(ephemeral("👍 Noté, merci !"));
        }
        if (id === DOWN) {
          return Response.json(downModal());
        }
        return Response.json(ephemeral("Bouton inconnu."));
      }
      if (interaction.type === 5 && interaction.data?.custom_id === DOWN_MODAL) {
        const comment =
          interaction.data?.components?.[0]?.components?.[0]?.value || "";
        ctx.waitUntil(
          enqueue(env, interaction, "noise", comment).catch((e) =>
            console.log("enqueue failed:", e),
          ),
        );
        return Response.json(
          ephemeral("👎 Noté avec votre commentaire, merci !"),
        );
      }
    } catch (e) {
      console.log("interaction failed:", e);
      return Response.json(ephemeral("Erreur interne, réessaie."));
    }
    return Response.json({ type: 6 });
}
