/** Sign-in sits outside the signed-in stacks, which set their own status bar styles. */
export function signInOptions(os: string, dark: boolean) {
  const options = { animation: "none" } as const;
  if (os !== "android") return options;
  return { ...options, statusBarStyle: dark ? "light" : "dark" } as const;
}
