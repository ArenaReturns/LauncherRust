import { expect, it } from 'vitest';
import { coverSrc, parseArticles } from './news';

const story = { title: 'Article', slug: 'article', publishedAt: '2026-12-10T10:00:00Z' };

it('ignore les doublons, les liens externes et les articles non publiés', () => {
  const items = parseArticles([
    story,
    story,
    { ...story, slug: '../x' },
    { ...story, slug: 'draft', publishedAt: null }
  ]);
  expect(items).toHaveLength(1);
  expect(coverSrc(items[0])).toBe('/background.jpg');
});

it('ne charge que les images Strapi et préfère les tailles intermédiaires', () => {
  const cover = { url: '/uploads/large.jpg', formats: { medium: { url: '/uploads/medium.jpg' } } };
  expect(coverSrc(parseArticles([{ ...story, cover }])[0])).toBe(
    'https://strapi.arenareturns.com/uploads/medium.jpg'
  );
  for (const url of [
    '//example.org/uploads/x.jpg',
    'javascript:alert(1)',
    '/uploads/x.svg',
    '/api/articles'
  ]) {
    expect(parseArticles([{ ...story, cover: { url } }])[0].cover).toBeNull();
  }
});

it('distingue une liste vide d’une réponse invalide', () => {
  expect(parseArticles([])).toEqual([]);
  expect(() => parseArticles([{}])).toThrow();
  expect(() => parseArticles(null)).toThrow();
});
