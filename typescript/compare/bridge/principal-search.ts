import * as original from '../../src/main/principal-search';
import { agree } from './agree';
export * from '../../src/main/principal-search';
const bodies = new WeakMap<object, string>();
export const parsePrincipalSearch = (body: string) => {
    const search = original.parsePrincipalSearch(body);
    if (search) bodies.set(search, body);
    return search;
};
export const contactPrincipalToken = agree('contactPrincipalToken', original.contactPrincipalToken);
export const emailOfContactPrincipalToken = agree('emailOfContactPrincipalToken', original.emailOfContactPrincipalToken);
export const searchContacts = (contacts: any, search: any) =>
    (bodies.has(search) ? agree('searchContacts', original.searchContacts, { send: (list, parsed) => [list, bodies.get(parsed)] }) : original.searchContacts)(contacts, search);
