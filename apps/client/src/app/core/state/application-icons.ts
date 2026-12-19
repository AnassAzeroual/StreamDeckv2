// Stable key for matching an installed application with its separately fetched
// icon. A PC can report two apps with the same name (e.g. x64/WOW variants), so
// the launch target + args identify an app rather than its display name.

export interface ApplicationIdentity {
  readonly path: string;
  readonly args: readonly string[];
}

const SEPARATOR = '\u0001';

export function applicationIconKey(application: ApplicationIdentity): string {
  return `${application.path}${SEPARATOR}${application.args.join(SEPARATOR)}`;
}
