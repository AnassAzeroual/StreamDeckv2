import { describe, expect, it } from 'vitest';
import { routes } from './app.routes';
import { deleteProfileUrl } from './features/profiles/profile-utils';

describe('app routes', () => {
  it('matches the delete-profile URL emitted by the profiles page', () => {
    expect(deleteProfileUrl('main')).toBe('/profiles/main/delete');
    expect(routes.some((route) => route.path === 'profiles/:profileId/delete')).toBe(true);
    expect(routes.some((route) => route.path === 'profiles/delete/:profileId')).toBe(false);
  });
});
