const VERIFICATION_PATH = "/google6522c3e47bc16eef.html";
const VERIFICATION_BODY = "google-site-verification: google6522c3e47bc16eef.html";

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname === VERIFICATION_PATH) {
      return new Response(VERIFICATION_BODY, {
        status: 200,
        headers: {
          "content-type": "text/html; charset=utf-8",
          "cache-control": "public, max-age=300",
        },
      });
    }
    return env.ASSETS.fetch(request);
  },
};
