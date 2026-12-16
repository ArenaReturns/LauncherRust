// Only display our own text, including when a native command or the WebView
// rejects with an unexpected string, path or URL.
export function playerMessage(error: unknown, fallback: string): string {
  switch (error) {
    case "timeout":
      return "Le serveur met trop de temps à répondre. Réessaie dans un instant.";
    case "connection":
      return "Connexion au serveur impossible. Vérifie ta connexion et réessaie.";
    case "service":
      return "Mise à jour indisponible. Réessaie dans quelques minutes.";
    case "diskFull":
      return "Disque plein. Libère de l’espace et réessaie.";
    case "permission":
      return "Accès aux fichiers refusé. Vérifie les droits du dossier.";
    case "busy":
      return "Une autre opération est en cours. Réessaie dans un instant.";
    case "invalidArguments":
      return "Arguments de lancement invalides. Vérifie les guillemets.";
    default:
      return fallback;
  }
}
