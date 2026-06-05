
# Notions de RUST

## Variables

In Rust, variables are immutable by default.
When a variable is immutable, once a value is bound to a name, you can't change that value.
You can make them mutable by adding `mut` in front of the variable name.

## Expressions vs Statements en Rust
Statement = une instruction qui fait quelque chose mais ne retourne rien :
```Rust
let x = 5;        // statement — déclare x, ne produit pas de valeur
println!("hi");   // statement — affiche, ne produit pas de valeur
```

Expression = quelque chose qui produit une valeur :
```Rust
5 + 3        // expression — produit 8
"hello"      // expression — produit une &str
x > 0        // expression — produit true/false
```
### La différence clé en Rust : le ;
Le point-virgule tue une expression et en fait un statement :

```Rust
5 + 3    // expression → produit 8
5 + 3;   // statement  → produit () (rien, "unit type")
```
### Pourquoi c'est important — les blocs {}
En Rust, un bloc {} retourne la valeur de sa dernière expression (sans ;) :

```Rust
let résultat = {
    let a = 2;
    let b = 3;
    a + b      // pas de ; → cette valeur est retournée
};
// résultat == 5
```
Et les fonctions marchent pareil :

```Rust
fn double(x: i32) -> i32 {
    x * 2      // pas de ; → valeur retournée
    // équivalent à : return x * 2;
}

fn double(x: i32) -> i32 {
    x * 2;     // ❌ avec ; → retourne () au lieu de i32 → erreur de compilation
}
```

## Match et Pattern Matching
La base : match c'est un switch sous stéroïdes
En C tu as switch, mais il ne marche qu'avec des entiers. En Rust, match fonctionne avec n'importe quel type, et surtout il est exhaustif — le compilateur t'oblige à gérer tous les cas possibles. Contrairement au switch en C/Java, pas de break — il n'y a pas de fall-through. Chaque branche est isolée.

### Match retourne une valeur
C'est là où ça devient intéressant — en Java switch est une instruction, en Rust match est une expression qui produit une valeur :
```rust
let message = match x {
    1 => "un",
    2 => "deux",
    _ => "autre",
};  // noter le point-virgule ici
```

## Enum
En Rust, enum est bien plus puissant qu'en Java ou C — ce n'est pas juste une liste de constantes, c'est un type qui peut contenir des données.
```rust
enum RecipeType {
    French(String), //we can store data in enum variant
    Thai(x: String, y: String),
    US(u8, u8, u8), //integers
}
Arborescence proposée pour Taskmaster

src/
├── main.rs          → point d'entrée UNIQUEMENT (instancie, lance)
├── config.rs        → structs de config + parsing YAML
├── supervisor.rs    → logique centrale : gère les programmes/processus
├── process.rs       → représente UN processus supervisé (état, PID, restarts...)
├── shell.rs         → shell interactif (rustyline + dispatch des commandes)
└── logger.rs        → système de logs vers fichier
let recipe1 = RecipeType::French(String::from("Bouillabaisse"));
```

On l'utilise toujours avec **match** pour extraire les données :
```rust
enum Message {
    Quitter,                        // rien
    Bouger { x: i32, y: i32 },     // struct anonyme
    Ecrire(String),                 // tuple
    Couleur(u8, u8, u8),            // plusieurs valeurs
}

let msg = Message::Bouger { x: 10, y: 20 };

match msg {
    Message::Quitter => println!("on quitte"),
    Message::Bouger { x, y } => println!("on va en {x}, {y}"),
    Message::Ecrire(texte) => println!("{texte}"),
    Message::Couleur(r, g, b) => println!("rgb({r},{g},{b})"),
}
```

Les deux enums les plus importants de Rust sont dans la stdlib et tu vas les voir partout :
Option<T> — remplace le null des autres langages :
```rust
enum Option<T> {
    Some(T),  // il y a une valeur
    None,     // pas de valeur
}
```
Result<T, E> — pour la gestion d'erreurs :
```rust 
enum Result<T, E> {
    Ok(T),   // succès
    Err(E),  // erreur
}
```
### Result<T, E> est un type générique
Les T et E sont des paramètres de type — des "trous" que Rust remplit selon le contexte :

```rust
Result<Child, io::Error>    // spawn() → succès = Child, erreur = io::Error
Result<String, ParseError>  // parsing → succès = String, erreur = ParseError  
Result<(), io::Error>       // wait()  → succès = "rien", erreur = io::Error
```
C'est le même Result, mais avec des types différents à l'intérieur. Le compilateur génère le bon code pour chaque cas.

En résumé, les enums Rust sont ce qu'on appelle des types algébriques — ils te permettent de modéliser précisément tous les états possibles d'une donnée, ce qui est une des raisons pour lesquelles Rust est si solide pour éviter les bugs à la compilation.

## Matcher sur des enums (le vrai usage)
C'est là que match prend tout son sens.
```rust
enum Forme {
    Cercle(f64),           // rayon
    Rectangle(f64, f64),   // largeur, hauteur
    Carre(f64),            // côté
}

let f = Forme::Rectangle(3.0, 4.0);

let aire = match f {
    Forme::Cercle(r)        => 3.14 * r * r,
    Forme::Rectangle(l, h)  => l * h,
    Forme::Carre(c)         => c * c,
};

println!("Aire : {aire}");
```
Le compilateur sait que Forme a 3 variantes — si tu en oublies une, ça ne compile pas. C'est une sécurité énorme comparé à un if/else en Java où tu peux facilement oublier un cas.

### Matcher sur Option<T> — adieu le NullPointerException
En Java, null est la source de bugs n°1. En Rust il n'existe pas — à la place tu as Option<T> et tu es forcé de gérer le cas "pas de valeur" :
```rust
fn diviser(a: f64, b: f64) -> Option<f64> {
    if b == 0.0 {
        None
    } else {
        Some(a / b)
    }
}

let resultat = diviser(10.0, 2.0);

match resultat {
    Some(valeur) => println!("Résultat : {valeur}"),
    None         => println!("Division par zéro !"),
}
```
Impossible d'utiliser valeur sans passer par le match — le compilateur t'y oblige.

### Matcher sur Result<T, E> — la gestion d'erreurs propre
En Java tu as les exceptions. En Rust tu as Result, et encore une fois match t'oblige à traiter le cas d'erreur :
```rust
use std::num::ParseIntError;

fn parser(s: &str) -> Result<i32, ParseIntError> {
    s.trim().parse::<i32>()
}

match parser("42") {
    Ok(n)  => println!("Nombre parsé : {n}"),
    Err(e) => println!("Erreur : {e}"),
}
```

### Les gardes : ajouter des conditions
#### Tu peux ajouter un if dans une branche — on appelle ça une garde :
```rust
let n = 15;

match n {
    x if x < 0  => println!("négatif"),
    0            => println!("zéro"),
    x if x % 2 == 0 => println!("{x} est pair"),
    x            => println!("{x} est impair"),
}
```

#### Matcher plusieurs valeurs à la fois
```rust
match x {
    1 | 2 | 3 => println!("petit"),
    4..=9     => println!("moyen"),  // plage inclusive
    _         => println!("grand"),
}
```

### Les raccourcis : if let et while let
Parfois tu ne veux matcher qu'un seul cas et ignorer les autres. Écrire un match complet est verbeux :
```rust
// version longue
match resultat {
    Some(v) => println!("{v}"),
    None    => {},  // on s'en fiche
}

// version courte avec if let
if let Some(v) = resultat {
    println!("{v}");
}
// while let fait pareil en boucle — tant que le pattern matche, on continue :
let mut stack = vec![1, 2, 3];

while let Some(top) = stack.pop() {
    println!("{top}");  // affiche 3, 2, 1
}
```

## ? operator:

En Rust, ? est un raccourci pour éviter d'écrire un match sur un Result ou un Option à chaque fois.
Sans ?, c'est verbeux :
```rust
fn lire_fichier() -> Result<String, std::io::Error> {
    let contenu = match std::fs::read_to_string("fichier.txt") {
        Ok(c)  => c,  // 1. on DÉBALLE le Result pour obtenir un String
        Err(e) => return Err(e),  // on remonte l'erreur
    };
    Ok(contenu)  // 2. on REMBALLE le String dans un Result pour le retourner
}
// Avec ?, c'est la même chose en beaucoup plus court :
fn lire_fichier() -> Result<String, std::io::Error> {
    let contenu = std::fs::read_to_string("fichier.txt")?; //Le ? dit : "si c'est Ok, déballe la valeur et continue — si c'est Err, retourne l'erreur immédiatement à l'appelant".
    Ok(contenu)
}
```
NB: tu ne peux utiliser ? que dans une fonction qui retourne elle-même un Result ou un Option. Sinon le compilateur refuse — parce que si ça échoue, il faut bien que l'erreur aille quelque part.

## Pas d'héritage

Rust n'a pas d'héritage de classes. À la place il y a les traits (équivalent des interfaces en Java/C++). Un trait définit un comportement qu'un type peut implémenter :

```rust
trait Stoppable {
    fn stop(&self);
}

impl Stoppable for ProgramConfig {
    fn stop(&self) { ... }
}
```
Et il y a les struct + impl qui remplace les classes (attributs + methodes).
Deux types de méthodes :

```rust
// The data (like a C struct)
struct ProgramConfig {
    cmd: String,
    numprocs: u32,
}

impl ProgramConfig {
    // "Static method" (no instance needed) — called with ::
    fn new(cmd: String) -> Self {
        ProgramConfig { cmd, numprocs: 1 }
    } // sorte de constructor !

    // Instance method — takes &self (read) or &mut self (write)
    fn describe(&self) {
        println!("{}", self.cmd);
    }
}

// Usage:
let p = ProgramConfig::new("nginx".to_string()); //:: like C++ static
p.describe(); // . like C++
```
Self = le type courant (raccourci pour ne pas répéter ProgramConfig).

#### NB: initialisation de la struct :
- On peut passer par une `fn new() -> Self` dans un `impl`:
```Rust
Self {
    champ1: valeur1,
    champ2: valeur2,
}
```
IMPORTANT: quand le nom du paramètre est identique au nom du champ:
```Rust
Self { config: config }  // verbeux
Self { config }          // ✅ shorthand — équivalent
```
- On peut init directement si tous les champs sont pub:
```Rust
let s = Supervisor {
    config: my_config,
    processes: HashMap::new(),
};
```
- On peut utiliser le trait Default :
```Rust
#[derive(Default)]
pub struct Supervisor {...}

let s = Supervisor::default();
```

## Visibilité:
Par défaut, tout est privé en Rust. Tu exposes explicitement avec pub :

**Déclaration         -->	Qui peut y accéder**
- fn foo()            --> Seulement le module courant
- pub fn foo()        --> N'importe qui
- pub(crate) fn foo() --> Seulement dans ce crate (inutile ici)

## Tutoriel serde_yml pour Taskmaster
1. Cargo.toml

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_yml = "0.0.12"

2. Struct simple — le cas de base

use serde::Deserialize;

#[derive(Deserialize)]
struct ProgramConfig {
    cmd: String,
    numprocs: u32,
    autostart: bool,
}
serde lit le YAML et remplit chaque champ par son nom. Si le champ YAML s'appelle cmd, le champ Rust doit aussi s'appeler cmd.

3. Champs optionnels — Option<T>
Si un champ peut être absent du YAML (ou null) :

#[derive(Deserialize)]
struct ProgramConfig {
    stdout: Option<String>,  // null ou absent → None
    env: Option<HashMap<String, String>>,
}

4. Enums — pour autorestart et stopsignal
#[serde(rename_all = "lowercase")] // "always" → Always, "never" → Never

## Accessibilité et protection des champs :
pub ne suffit pas pour modifier un champ
Pour modifier un champ, il faut une référence mutable (&mut). pub seul ne donne que la lecture si tu ne passes qu'une référence immuable :

```Rust
// ✅ lecture seule — même avec un champ pub
fn affiche(config: &ProgramConfig) {
    println!("{}", config.cmd); // ok
    config.cmd = "autre".to_string(); // ❌ erreur — référence immuable
}

// ✅ modification possible seulement si on passe &mut explicitement
fn modifie(config: &mut ProgramConfig) {
    config.cmd = "autre".to_string(); // ok
}
```
La protection en Rust vient de l'ownership, pas des getters
En Java, tu protèges avec private + getter sans setter.
En Rust, tu protèges en contrôlant qui reçoit &mut.

Pour la config de Taskmaster :
```Rust
// Le supervisor stocke la config — il ne donne jamais &mut vers l'extérieur
pub struct Supervisor {
    config: TaskmasterConfig,  // privé
}

impl Supervisor {
    // Donne accès en lecture seule
    pub fn get_config(&self) -> &TaskmasterConfig {
        &self.config  // référence immuable — personne ne peut modifier
    }
}
```

## Non-Lexical Lifetimes (NLL) :

- Une référence ne vit pas forcément jusqu’à la fin du bloc
- Elle vit jusqu’à sa dernière utilisation réelle
- Le compilateur analyse le flux du code pour déterminer exactement quand l’emprunt se termine

#### Règle fondamentale :  À un instant donné, on peut avoir :

- ✅ soit une seule référence mutable
- ✅ soit plusieurs références immuables
- ❌ mais jamais les deux en même temps

## Les closures en Rust
Une closure, c'est une fonction anonyme qui peut capturer son environnement.

Syntaxe de base

// Fonction normale
fn add(x: i32, y: i32) -> i32 { x + y }

// Closure équivalente
let add = |x, y| x + y;

// Avec accolades si plusieurs lignes
let add = |x, y| {
    let result = x + y;
    result
};
Les paramètres sont entre || au lieu de ().

### Ce qui les rend spéciales : la capture
```rust
let seuil = 5; // variable de l'environnement

// La closure "capture" seuil — une fonction normale ne pourrait pas faire ça
let est_grand = |n| n > seuil;
```

### 3 façons de capturer :
- par référence &T = lecture simple
- par référence mutable (&mut T) = modification
- par valeur (ownership: move) pour threads, futures
```rust
let mut compteur = 0;
let mut incrementer = || { compteur += 1; };
incrementer();
incrementer();
// compteur == 2

let data = vec![1, 2, 3];
// move force le transfert d'ownership vers la closure
let afficher = move || println!("{:?}", data);
// data n'est plus accessible ici
```
Pour mieux visualiser les 3 cas :
```rust
// Lecture seule — capture par &
jobs.iter().filter(|job| job.status == Status::Running);

// Modification — capture par &mut
jobs.iter_mut().for_each(|job| job.status = Status::Stopped);

// Ownership transféré — move (ex: passage à un thread)
let handle = std::thread::spawn(move || {
    // jobs appartient maintenant au thread
    println!("{:?}", jobs);
});
```
## Good practice :
- Avoid to use Expect and Unwrap as the programm will panic if an error is encountered. Best for writing quick code, tests...