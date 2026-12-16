import { readPreference } from "./preferences";

export type Article = {
  slug: string;
  title: string;
  publishedAt: string;
  cover: { url: string } | null;
};

const origin = "https://strapi.arenareturns.com";

function imageUrl(value: unknown) {
  if (typeof value !== "string" || !value) return null;
  try {
    const url = new URL(value, origin);
    if (url.origin === origin && /^\/uploads\/[\w.-]+\.(png|jpe?g|webp|avif|gif)$/i.test(url.pathname))
      return { url: origin + url.pathname };
  } catch {
    // An invalid image must not hide an article.
  }
  return null;
}

export function coverSrc(article: Article) {
  return article.cover?.url ?? "/background.jpg";
}

export function parseArticles(data: unknown): Article[] {
  if (!Array.isArray(data)) throw new Error("Flux invalide");
  const items: Article[] = [];
  for (const item of data) {
    if (
      typeof item?.slug !== "string" ||
      !/^[a-z0-9_-]{1,255}$/i.test(item.slug) ||
      typeof item.title !== "string" ||
      !item.title.trim() ||
      typeof item.publishedAt !== "string" ||
      !Number.isFinite(Date.parse(item.publishedAt))
    )
      continue;
    const formats = item.cover?.formats;
    items.push({
      slug: item.slug,
      title: item.title.trim().slice(0, 300),
      publishedAt: new Date(item.publishedAt).toISOString(),
      cover: imageUrl(formats?.medium?.url) ?? imageUrl(formats?.small?.url) ?? imageUrl(item.cover?.url)
    });
  }
  if (data.length && !items.length) throw new Error("Articles invalides");
  items.sort((a, b) => Date.parse(b.publishedAt) - Date.parse(a.publishedAt));
  return items.filter((a, index) => items.findIndex((b) => b.slug === a.slug) === index).slice(0, 3);
}

export function initialArticles() {
  const cache = readPreference("articles");
  if (cache) {
    try {
      return parseArticles(JSON.parse(cache));
    } catch {
      // Ignore a damaged or outdated cache.
    }
  }
  return [];
}

const date = new Intl.DateTimeFormat("fr-FR", {
  day: "numeric",
  month: "short",
  year: "numeric",
  timeZone: "Europe/Paris"
});
export const published = (a: Article) => date.format(new Date(a.publishedAt));
export const headline = (a: Article) => a.title.replace(/^\[[^\]]+\]\s*/, "") || a.title;
