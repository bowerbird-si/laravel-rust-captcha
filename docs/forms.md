# Forms and views

Render a session captcha in MiniJinja, Blade or Rust, then validate the answer with the same rule.

## MiniJinja functions

| Function | What | PHP |
| --- | --- | --- |
| `captcha_src(profile="default")` | The image URL, with a random query so browsers don't reuse a cached image | `captcha_src($config)` |
| `captcha_img(profile="default", **attrs)` | An `<img>` tag | `captcha_img($config, $attrs)` |
| `captcha_field(challenge)` | A keyed challenge's image and hidden key field | none; see [Keyed challenges](keyed.md) |

`captcha_img` escapes attribute values, keeps only safe attribute names (no `on*` handlers, `style`
or `srcset`), reserves `src`, and adds `alt="captcha"` when you don't give an `alt`. Its output is
marked safe, so don't escape it again:

```html
{{ captcha_img('flat', class='captcha', alt='Type the characters') }}
```

## Blade views

Enable the optional `oxblade` feature on `laravel-rust-captcha` and add `oxblade-laravel` with
version `>=0.3.4, <0.4` to your app. MiniJinja stays enabled by default. Register both providers
in your app's `with_providers` closure:

```rust
use laravel::Application;
use laravel_rust_captcha::CaptchaServiceProvider;
use oxblade_laravel::{BladeEngine, BladeServiceProvider};

Application::configure()
    .with_providers(|providers| {
        providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        providers.add(CaptchaServiceProvider::new());
    })
    .with_middleware(|middleware, config| {
        CaptchaServiceProvider::configure_input(middleware, config, &[]);
    });
```

In a `.blade.html` template, render the image next to the answer input:

```blade
<x-captcha profile="flat" class="captcha" alt="Type the characters" />
<input type="text" name="captcha" autocomplete="off">
```

Use `<x-captcha />` for the `default` profile, or use `config="flat"` as an alias for
`profile="flat"`. Giving both props a value is a render error. The component renders an image, not
an answer input or a keyed challenge.

The provider also registers `captcha_src()` for a fresh image URL, `captcha_img()` for the
image tag, and `captcha_field(challenge)` for a [keyed challenge](keyed.md) from the handler.
The URL and image helpers take an optional profile name. The image helper also takes a Blade
map of attributes, with or without a profile:

```blade
{{ captcha_img('flat', { class: 'captcha', alt: 'Type the characters' }) }}
```

Blade rejects empty profile names and names containing anything other than ASCII letters,
digits, hyphens and underscores with a render error.

Both the image helper and the component use the same attribute allowlist and escaping as
MiniJinja. They ignore unsafe attributes, including `src` overrides and event handlers.
Pass plain text to attributes. Values already escaped with Blade's `e()` are still treated as
text, so their ampersands are escaped again.

## A refresh button

Each image request issues a new challenge, and only the latest one counts. A refresh button only needs a
new image URL:

```html
<img id="captcha" src="{{ captcha_src('contact') }}" alt="captcha">
<button type="button" onclick="const i = document.getElementById('captcha');
  i.src = i.src.split('?')[0] + '?' + Date.now()">New image</button>
```

## From Rust

```rust
let url = laravel_rust_captcha::src("contact");
let tag = laravel_rust_captcha::img("contact", [("class", "captcha")]);
```

For Inertia, pass `src("contact")` as a prop, as PHP apps pass `captcha_src('contact')`.

## After a failed form

A correct answer is used up even when another field fails, so the redirected form needs a new image.
`captcha_src()` gives a new URL on every render, so the browser loads one. The answer itself is never
flashed back as old input.

## Accessibility

An image captcha excludes people who can't see it. Offer another way to reach you next to the form,
such as a contact address or a support link. An audio alternative is planned.
