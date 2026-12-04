/**
 * Global search (Ctrl+K) — docs/v3/08-dashboard-contract.md §8.
 *
 * There is NO kernel search endpoint in v3.0 (no `/api/search`
 * route), so one query fans out to the existing list endpoints and
 * the results are merged here. Each source is independently guarded:
 * a source that fails (plugin inactive, 403 for non-admins) simply
 * contributes nothing — the search never errors as a whole.
 *
 * Known gap (contract §9.2): products, courses and users have no
 * server-side search parameter, so they are client-filtered from
 * page 1 only — a match past the first page is missed. A kernel
 * `/api/search` is the fix.
 */
import { api } from "./api";
import type { IconName } from "../components/icons";
import type { PostList, SchoolCourseList, UserList } from "./types";

export interface SearchHit {
  id: string;
  label: string;
  group: "Posts" | "Pages" | "Products" | "Courses" | "Users";
  icon: IconName;
  href: string;
}

const MAX_PER_SOURCE = 5;
const MAX_TOTAL = 20;

function includes(haystack: string, needle: string): boolean {
  return haystack.toLowerCase().includes(needle);
}

async function searchPosts(query: string, type: "post" | "page"): Promise<SearchHit[]> {
  try {
    const list = await api.get<PostList>(
      `/api/posts?type=${type}&search=${encodeURIComponent(query)}&per_page=${MAX_PER_SOURCE}`,
    );
    return list.posts.map((p) => ({
      id: `${type}-${p.id}`,
      label: p.title || "(untitled)",
      group: type === "post" ? "Posts" : "Pages",
      icon: type === "post" ? "posts" : "pages",
      href: `#/${type === "post" ? "posts" : "pages"}/${p.id}/edit`,
    }));
  } catch {
    return [];
  }
}

async function searchProducts(query: string): Promise<SearchHit[]> {
  try {
    const list = await api.listProducts(1);
    return list.products
      .filter((p) => includes(p.name, query) || (p.sku !== undefined && includes(p.sku, query)))
      .slice(0, MAX_PER_SOURCE)
      .map((p) => ({ id: `product-${p.id}`, label: p.name, group: "Products" as const, icon: "commerce" as const, href: "#/commerce" }));
  } catch {
    // Market inactive (or no permission) — the source just drops out.
    return [];
  }
}

async function searchCourses(query: string): Promise<SearchHit[]> {
  try {
    const list = await api.get<SchoolCourseList>("/api/school/courses?page=1&per_page=20");
    return list.items
      .filter((c) => includes(c.title, query))
      .slice(0, MAX_PER_SOURCE)
      .map((c) => ({ id: `course-${c.id}`, label: c.title, group: "Courses" as const, icon: "book" as const, href: "#/school" }));
  } catch {
    return [];
  }
}

async function searchUsers(query: string): Promise<SearchHit[]> {
  try {
    const list = await api.get<UserList>("/api/users?page=1&per_page=20");
    return list.users
      .filter((u) => includes(u.login, query) || includes(u.displayName, query) || includes(u.email, query))
      .slice(0, MAX_PER_SOURCE)
      .map((u) => ({ id: `user-${u.id}`, label: `${u.displayName} (${u.login})`, group: "Users" as const, icon: "user" as const, href: "#/users" }));
  } catch {
    // Non-admins get 403 here — users simply do not appear in search.
    return [];
  }
}

/**
 * Search posts, pages, products, courses and users from one box.
 * `edu` / `market` come from the shell's strict suite gate, so no
 * query is ever sent to an inactive plugin's endpoints. Returns at
 * most 20 hits, posts first, then pages, products, courses, users.
 * A query shorter than 2 characters returns nothing (the palette
 * keeps showing its static entries instead).
 */
export async function globalSearch(
  query: string,
  opts: { edu: boolean; market: boolean },
): Promise<SearchHit[]> {
  const q = query.trim();
  if (q.length < 2) return [];
  const sources: Array<Promise<SearchHit[]>> = [searchPosts(q, "post"), searchPosts(q, "page")];
  if (opts.market) sources.push(searchProducts(q));
  if (opts.edu) sources.push(searchCourses(q));
  sources.push(searchUsers(q));
  const groups = await Promise.all(sources);
  return groups.flat().slice(0, MAX_TOTAL);
}
