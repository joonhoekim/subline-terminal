// The Korean documents: /ko/ itself is README.ko.md, the rest are /ko/ and the English route.
import type { Metadata } from "next";
import { notFound } from "next/navigation";
import DocPage from "@/components/DocPage";
import { findDocBySlug, getDocs } from "@/lib/docs";

export const dynamicParams = false;

export function generateStaticParams() {
  return getDocs()
    .filter((d) => d.lang === "ko")
    .map((d) => ({ slug: d.slug.slice(1) }));
}

type Props = { params: Promise<{ slug?: string[] }> };

const find = (slug: string[] = []) => findDocBySlug(["ko", ...slug]);

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const entry = find((await params).slug);
  // the front page keeps the site's own title
  return entry && entry.slug.length > 1 ? { title: entry.title } : {};
}

export default async function Doc({ params }: Props) {
  const entry = find((await params).slug);
  if (!entry) notFound();
  return <DocPage entry={entry} />;
}
