// Edge Function di Supabase: elimina l'account dell'utente autenticato,
// i file nel bucket `avatars/<user_id>/` e, a cascata (ON DELETE CASCADE),
// tutte le sue righe nelle tabelle sincronizzate.

import { createClient } from "jsr:@supabase/supabase-js@2";

Deno.serve(async (req: Request) => {
  if (req.method !== "POST") {
    return new Response(JSON.stringify({ error: "method_not_allowed" }), {
      status: 405,
      headers: { "Content-Type": "application/json" },
    });
  }

  const authHeader = req.headers.get("Authorization");
  if (!authHeader?.startsWith("Bearer ")) {
    return new Response(JSON.stringify({ error: "unauthorized" }), {
      status: 401,
      headers: { "Content-Type": "application/json" },
    });
  }

  const url = Deno.env.get("SUPABASE_URL")!;
  const anonKey = Deno.env.get("SUPABASE_ANON_KEY")!;
  const serviceKey = Deno.env.get("SUPABASE_SERVICE_ROLE_KEY")!;

  // Verifica il JWT del chiamante tramite il client con chiave pubblica
  const caller = createClient(url, anonKey, {
    global: { headers: { Authorization: authHeader } },
    auth: { persistSession: false, autoRefreshToken: false },
  });
  const { data: userData, error: userErr } = await caller.auth.getUser();
  if (userErr || !userData?.user) {
    return new Response(JSON.stringify({ error: "invalid_token" }), {
      status: 401,
      headers: { "Content-Type": "application/json" },
    });
  }

  const userId = userData.user.id;
  const admin = createClient(url, serviceKey, {
    auth: { persistSession: false, autoRefreshToken: false },
  });

  // 1. Rimuovi tutti i file dell'avatar dal bucket privato a pagine, prima di
  //    eliminare l'account: se la pulizia fallisce si interrompe senza lasciare
  //    file orfani e l'utente può riprovare in modo pulito.
  const BATCH_SIZE = 100;
  const MAX_CLEANUP_BATCHES = 20;
  let storageCleared = false;

  for (let batch = 0; batch < MAX_CLEANUP_BATCHES; batch++) {
    const { data: files, error: listErr } = await admin.storage
      .from("avatars")
      .list(userId, { limit: BATCH_SIZE, offset: 0 });

    if (listErr) {
      return new Response(
        JSON.stringify({
          error: "storage_cleanup_failed",
          details: listErr.message,
        }),
        {
          status: 500,
          headers: { "Content-Type": "application/json" },
        },
      );
    }

    if (!files || files.length === 0) {
      storageCleared = true;
      break;
    }

    // Esclude eventuali voci segnaposto o sottocartelle virtuali senza nome/id validi
    const paths = files
      .filter(
        (f) =>
          Boolean(f.id) &&
          typeof f.name === "string" &&
          f.name.trim().length > 0 &&
          !f.name.endsWith("/") &&
          f.name !== ".emptyFolderPlaceholder",
      )
      .map((f) => `${userId}/${f.name}`);

    if (paths.length === 0) {
      storageCleared = true;
      break;
    }

    const { error: removeErr } = await admin.storage
      .from("avatars")
      .remove(paths);

    if (removeErr) {
      return new Response(
        JSON.stringify({
          error: "storage_cleanup_failed",
          details: removeErr.message,
        }),
        {
          status: 500,
          headers: { "Content-Type": "application/json" },
        },
      );
    }

    if (files.length < BATCH_SIZE) {
      storageCleared = true;
      break;
    }
  }

  if (!storageCleared) {
    return new Response(
      JSON.stringify({
        error: "storage_cleanup_failed",
        details: "max_cleanup_iterations_exceeded",
      }),
      {
        status: 500,
        headers: { "Content-Type": "application/json" },
      },
    );
  }

  // 2. Elimina l'utente da auth.users (ON DELETE CASCADE rimuove tutte le tabelle)
  const { error: deleteErr } = await admin.auth.admin.deleteUser(userId);
  if (deleteErr) {
    return new Response(JSON.stringify({ error: deleteErr.message }), {
      status: 500,
      headers: { "Content-Type": "application/json" },
    });
  }

  return new Response(JSON.stringify({ deleted: true }), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  });
});
