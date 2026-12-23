# Camera and Photos

## Introduction

Most apps need a photo sooner or later: a receipt, a profile picture, a damaged parcel. The `camera` plugin opens the phone's camera or its photo library from your Inertia pages, and hands each photo back as an ordinary JavaScript `File`. You upload it with an Inertia form, and your Laravel Rust handler stores it like any other upload.

> **Caution**
>
> The camera plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Installing the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. If you would like to take photos, also tell your users why the app needs the camera:

```toml title="lairport.toml"
[plugins]
camera = true

[permissions]
camera = "Take photos of your receipts."
```

The next time you run `lairport sync`, or `dev` or `build`, the plugin is added to your app. Picking from the photo library doesn't need a permission at all, since the system's picker runs outside your app and only hands over what your user picks. If your app only picks from the photo library, you may leave the `camera` permission out. If it saves to the photo library, iOS asks your user first, so add a `save_photos` reason too, as described in [Saving to the Photo Library](#saving-to-the-photo-library). Running `lairport install camera` adds both reasons for you to reword.

## Taking a Photo

The `takePhoto` method opens the camera. It resolves the photo as a `File`, or `null` when your user cancels or doesn't allow the camera. Since the result is a `File`, it goes straight into an Inertia form:

```tsx title="resources/js/pages/Receipts/Create.tsx"
import { useForm } from '@inertiajs/react';
import { native } from '@lairport/core';

export default function Create() {
    const form = useForm<{ merchant: string; photo: File | null }>({ merchant: '', photo: null });

    async function takePhoto() {
        form.setData('photo', await native.camera.takePhoto({ maxSize: 2000 }));
    }

    return (
        <form onSubmit={(event) => { event.preventDefault(); form.post('/receipts'); }}>
            <input value={form.data.merchant} onChange={(event) => form.setData('merchant', event.target.value)} />

            <button type="button" onClick={takePhoto}>Take a photo</button>
            {form.data.photo && <img src={URL.createObjectURL(form.data.photo)} alt="The receipt" />}
            {form.errors.photo && <p>{form.errors.photo}</p>}

            <button disabled={form.processing}>Save receipt</button>
        </form>
    );
}
```

Inertia sends a form that holds a `File` as `multipart/form-data`, so your handler receives the photo as an `UploadedFile`, validates it, and stores it:

```rust title="src/http/handlers/receipts.rs"
#[laravel::input]
pub struct StoreReceipt {
    #[validate(required, max_length(100))]
    merchant: String,
    #[validate(image, max_kilobytes(10240))]
    photo: Option<UploadedFile>,
}

pub async fn store(user: Authenticated<User>, Valid(form): Valid<StoreReceipt>) -> laravel::Result<Redirect> {
    let photo_path = match form.photo {
        Some(photo) => Some(photo.store("receipts").disk("local").await?),
        None => None,
    };

    create!(Receipt { user_id: user.id, merchant: &form.merchant, photo_path }).await?;

    Ok(redirect!(index).with("status", "Receipt saved."))
}
```

Phone cameras take large photos, often 4 to 12 MB. If you would like to upload a smaller one, you may pass the `maxSize` option, the longest side in pixels. The photo is scaled down and saved as a JPEG, turned the right way up, and without its location or other metadata. The `quality` option sets the JPEG quality, from `0` to `1`, and defaults to `0.8`. Without `maxSize`, the photo keeps its full size, and on Android it is the camera's own file, metadata and all.

If you would like the camera to open facing your user, as for a profile picture, you may pass `camera: 'front'`. iOS always honors it; on Android, it is a hint that most camera apps follow:

```js
const selfie = await native.camera.takePhoto({ camera: 'front', maxSize: 1024 });
```

## Recording a Video

The `recordVideo` method opens the camera to record a video, and resolves it as a `File`, or `null` when your user cancels. If you would like to limit its length, you may pass the `maxDuration` option, in seconds:

```js
const video = await native.camera.recordVideo({ maxDuration: 30 });
```

On iOS, recording a video records sound too, so the camera also needs a `microphone` permission:

```toml title="lairport.toml"
[permissions]
camera = "Record a video of the damage."
microphone = "Record the sound with your video."
```

## Picking From the Photo Library

The `gallery.pickOne` method opens the phone's photo library and resolves the photo your user picks, or `null` when they cancel:

```js
const avatar = await native.gallery.pickOne({ maxSize: 1024 });
```

To let your user pick several, use the `pick` method instead. It resolves an array of files in the order your user picked them, or an empty array when they cancel. You may pass the `limit` option to cap how many they may pick. Android 10 and earlier don't have the system photo picker, so there your user may choose more, and you receive the first ones up to the limit:

```js
const photos = await native.gallery.pick({ limit: 5, maxSize: 2000 });

form.setData('photos', photos);
```

By default, the library shows only photos. If you would like videos instead, pass `type: 'video'`, or `type: 'any'` for both. The `maxSize` and `quality` options scale photos down as `takePhoto` does, and leave videos as they are. On iOS, a HEIC photo always comes back as a JPEG, since browsers and most servers can't show HEIC.

## Saving to the Photo Library

The `gallery.save` method goes the other way: it puts a photo or video your page has into the phone's photo library, where your user finds it in the Photos or Gallery app. It takes a `File` or `Blob`, such as a photo from `takePhoto`, an image your page drew on a canvas, or a video your page fetched:

```js
const response = await fetch(`/receipts/${receipt.id}/photo`);
const saved = await native.gallery.save(await response.blob());

if (saved) {
    native.toast('Saved to Photos.');
}
```

It resolves where the photo went, as `{ id, name }`: on Android, `id` is the photo's `content://` address, and on iOS, its identifier in the photo library. On Android, the photo goes in an album named after your app. If your user doesn't allow the photo library, `save` resolves `null`.

For a large video, you may save the file `native.files.download` wrote instead, by its `path`. The file goes straight from the app's folder to the library, without passing through your page. In a browser, `path` is `null`, because the browser keeps the file in its own downloads:

```js
const video = await native.files.download(signedUrl);

if (video.path) {
    await native.gallery.save(video.path);
}
```

Only photos and videos may be saved, such as JPEG, PNG, HEIC, MP4, and MOV files. Anything else, such as a PDF, throws an error. A `Blob` has no name, so it is saved as `photo` or `video` with its type's extension.

On iOS, saving asks your user for permission to add to their photo library, which never shows your app their other photos. Tell them why in your `lairport.toml` file:

```toml title="lairport.toml"
[permissions]
save_photos = "Save your receipts to Photos."
```

Android 10 and later need no permission at all. On Android 9 and earlier, the same `save_photos` key lets your app ask for storage, and the phone asks your user the first time your app saves.

## Running in a Browser

Your pages keep working in a browser. There, each method opens the browser's file chooser instead, which on a phone's browser offers the camera too. The `save` method downloads the file to the browser's downloads instead, and resolves with an `id` of `null`. The files come back as your user chose them, without `maxSize` scaling. Browsers only open the file chooser in response to a tap, so call these methods from a button's click handler. The desktop app on macOS, Windows, and Linux works the same way.

## Handling Permissions

The first time your app opens the camera, the phone asks your user to allow it, showing your `camera` permission's text on iOS. If they don't allow it, `takePhoto` and `recordVideo` resolve `null`, as if they cancelled. iOS doesn't ask a second time, and Android stops asking once your user has said no twice, so your page may tell them they can allow the camera in the phone's Settings app.

If the `camera` permission is missing from your `lairport.toml` file, `takePhoto` throws an error that says which line to add. The same is true of `recordVideo` on iOS without the `microphone` permission, and of `gallery.save` without the `save_photos` permission, on iOS and on Android 9 and earlier. The camera and the photo library open one at a time, so a second call while one is open, such as from a double tap, throws an error too.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide to see the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
